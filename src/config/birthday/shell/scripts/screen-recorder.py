#!/usr/bin/env python3
"""Screen recording backend for birthday.

`run` lives inside the transient user unit the bar starts (birthday-screenrec.service), so a
recording outlives the shell and is finalised with SIGINT when the session stops.
It owns exactly one gpu-screen-recorder process, drives it over gsr's IPC socket and
publishes every state change to a JSON file the bar watches with inotify.

  run       record until SIGINT/SIGTERM; SIGUSR1 pauses, SIGUSR2 resumes, SIGHUP republishes
  reap      ExecStopPost of the unit: settle a state the helper never got to finish
  rescue    finalise partial recordings a crash left behind
  thumbs    print one JSON line (thumbnail + duration) per video, generating what is missing
  probe     report dependencies, the videos directory and leftover partials as JSON
"""

import argparse
import fcntl
import glob
import hashlib
import json
import os
import pathlib
import re
import select
import shutil
import signal
import socket
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor, as_completed
from datetime import datetime

UNIT = "birthday-screenrec.service"
APP_NAME = "Screen recorder"
PARTIAL_RE = re.compile(r"^\.(Recording_.+\.mp4)\.part$")

# Below this nothing starts; below the running floor an active recording is stopped and saved.
MIN_START_FREE = 2 * 1024 ** 3
MIN_RUN_FREE = 512 * 1024 ** 2
SPACE_CHECK_SECONDS = 5

FIRST_FRAME_TIMEOUT = 15
STOP_TIMEOUT = 300
THUMB_WIDTH = 320
THUMB_JOBS = 2

LIVE_STATES = ("starting", "recording", "paused", "finalizing")
THUMB_NAME_RE = re.compile(r"^[0-9a-f]{32}\.jpg$")

# ffmpeg/ffprobe children of this process, so a cancelled batch can stop exactly these.
CHILDREN = set()


def run_child(cmd, timeout, text=False):
    proc = subprocess.Popen(cmd, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                            stderr=subprocess.PIPE, text=text)
    CHILDREN.add(proc)
    try:
        out, err = proc.communicate(timeout=timeout)
    except subprocess.TimeoutExpired:
        proc.kill()
        out, err = proc.communicate()
    finally:
        CHILDREN.discard(proc)
    return subprocess.CompletedProcess(cmd, proc.returncode, out, err)


def log(*parts):
    print("birthday-screenrec:", *parts, file=sys.stderr, flush=True)


def mono():
    # CLOCK_MONOTONIC: the clock gsr stamps its first frame with and QElapsedTimer runs on.
    return time.monotonic()


def atomic_write_json(path, payload):
    directory = os.path.dirname(path)
    os.makedirs(directory, mode=0o700, exist_ok=True)
    tmp = f"{path}.{os.getpid()}.tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        json.dump(payload, f)
    os.replace(tmp, path)


def read_json(path, fallback):
    try:
        with open(path, encoding="utf-8") as f:
            return json.load(f)
    except (OSError, ValueError):
        return fallback


def home():
    return os.path.expanduser("~")


def videos_dir():
    # Read the way GLib's g_get_user_special_dir does, like capture.rs.
    config = os.environ.get("XDG_CONFIG_HOME") or os.path.join(home(), ".config")
    value = ""
    try:
        with open(os.path.join(config, "user-dirs.dirs"), encoding="utf-8") as f:
            for line in f:
                m = re.match(r"^\s*XDG_VIDEOS_DIR\s*=\s*(.*)$", line)
                if m:
                    value = m.group(1).strip()
    except OSError:
        pass
    if value.startswith('"'):
        value = value[1:].split('"', 1)[0]
    if value == "$HOME" or value.startswith("$HOME/"):
        path = home() + value[len("$HOME"):]
    elif value.startswith("/"):
        path = value
    else:
        path = os.path.join(home(), "Videos")
    return path.rstrip("/") or "/"


def cache_dir():
    base = os.environ.get("XDG_CACHE_HOME") or os.path.join(home(), ".cache")
    return os.path.join(base, "birthday", "recording-thumbs")


def fmt_duration(ms):
    s = int(round(ms / 1000))
    return f"{s // 3600:02d}:{s % 3600 // 60:02d}:{s % 60:02d}"


def fmt_size(n):
    for unit in ("B", "KB", "MB", "GB"):
        if n < 1024 or unit == "GB":
            return f"{n:.0f} {unit}" if unit in ("B", "KB") else f"{n:.1f} {unit}"
        n /= 1024
    return f"{n:.1f} GB"


# ---------------------------------------------------------------- notifications


def _gv_str(s):
    # GVariant text strings accept the same escapes JSON produces.
    return json.dumps(str(s))


def notify(summary, body, *, quiet=False, open_path="", image="", urgency=1):
    """Post through org.freedesktop.Notifications so the bar's own server shows it.

    Fire and forget: the bar routes the Open action itself from the x-birthday-open hint,
    so nothing here has to wait for the user.
    """
    if not shutil.which("gdbus"):
        return
    actions = "@as []"
    hints = [f'"urgency": <byte {int(urgency)}>']
    if quiet:
        hints.append('"x-birthday-quiet": <true>')
    if open_path:
        actions = "[" + ", ".join(_gv_str(x) for x in ("default", "Open", "open", "Open")) + "]"
        hints.append(f'"x-birthday-open": <{_gv_str(open_path)}>')
    if image:
        # A bare path reads as an icon name to some servers; the spec's file:// URI does not.
        hints.append(f'"image-path": <{_gv_str(pathlib.Path(image).as_uri())}>')
    cmd = [
        "gdbus", "call", "--session", "--timeout", "3",
        "--dest", "org.freedesktop.Notifications",
        "--object-path", "/org/freedesktop/Notifications",
        "--method", "org.freedesktop.Notifications.Notify",
        # Without the separator gdbus reads the expire timeout, -1, as an option of its own.
        "--", APP_NAME, "0", "", summary, body, actions, "{" + ", ".join(hints) + "}", "-1",
    ]
    try:
        out = subprocess.run(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True, timeout=5)
    except (OSError, subprocess.SubprocessError) as e:
        log("notify failed:", e)
        return
    if out.returncode != 0:
        log("notify failed:", (out.stderr or "").strip().splitlines()[-1:] or out.returncode)


# ---------------------------------------------------------------- media helpers


def ffprobe(path):
    """Duration (ms) and first video stream geometry, or None when unreadable."""
    try:
        out = run_child(
            ["ffprobe", "-v", "error", "-show_entries", "format=duration",
             "-show_entries", "stream=codec_type,width,height", "-of", "json", path],
            timeout=30, text=True)
    except (OSError, subprocess.SubprocessError):
        return None
    if out.returncode != 0:
        return None
    try:
        info = json.loads(out.stdout or "{}")
    except ValueError:
        return None
    video = next((s for s in info.get("streams", []) if s.get("codec_type") == "video"), None)
    try:
        duration = float(info.get("format", {}).get("duration", "nan"))
    except (TypeError, ValueError):
        duration = float("nan")
    if video is None or not duration == duration or duration <= 0:
        return None
    return {"durationMs": int(duration * 1000), "width": video.get("width", 0), "height": video.get("height", 0)}


def unique_path(directory, name):
    stem, ext = os.path.splitext(name)
    candidate = os.path.join(directory, name)
    n = 2
    while os.path.exists(candidate) or os.path.exists(partial_of(candidate)):
        candidate = os.path.join(directory, f"{stem}_{n}{ext}")
        n += 1
    return candidate


def partial_of(final_path):
    d, name = os.path.split(final_path)
    return os.path.join(d, f".{name}.part")


def publish(final_path, partial):
    """Move a finished partial to its final name without ever replacing an existing file."""
    target = final_path
    if os.path.exists(target):
        target = unique_path(os.path.dirname(final_path), os.path.basename(final_path))
    try:
        # link() fails on an existing name, so a file appearing in between is never overwritten.
        os.link(partial, target)
        os.unlink(partial)
    except FileExistsError:
        return publish(final_path, partial)
    except OSError:
        # Filesystems without hard links: rename is the best left, checked just before.
        if os.path.exists(target):
            target = unique_path(os.path.dirname(final_path), os.path.basename(final_path))
        os.rename(partial, target)
    return target


def first_damaged_pts(partial):
    """Offset (s) from the file's start of the first packet a kill cut short, or None when all are whole.

    The last fragment of a killed recording can end mid-frame; the demuxer hands that frame
    over flagged corrupt, and copied as is it would decode as garbage at the very end.
    """
    size = os.path.getsize(partial)
    try:
        r = run_child(
            ["ffprobe", "-v", "quiet", "-show_entries", "format=start_time:packet=pts_time,pos,size,flags",
             "-of", "compact=p=0", partial],
            timeout=300, text=True)
    except (OSError, subprocess.SubprocessError):
        return None
    cut = None
    start = 0.0
    for line in (r.stdout or "").splitlines():
        kv = dict(f.split("=", 1) for f in line.split("|") if "=" in f)
        if "start_time" in kv:
            try:
                start = float(kv["start_time"])
            except ValueError:
                pass
            continue
        try:
            pts = float(kv.get("pts_time", "nan"))
            pos, n = int(kv.get("pos", "-1")), int(kv.get("size", "0"))
        except ValueError:
            continue
        damaged = "C" in kv.get("flags", "") or (pos >= 0 and pos + n > size)
        if damaged and pts == pts and (cut is None or pts < cut):
            cut = pts
    # ffmpeg's input -to counts from the start time, not from zero.
    return None if cut is None else max(0.0, cut - start)


def keep_as_is(partial, final_path):
    """A recording that can be played but not remuxed, as on a full disk, is kept the way it is."""
    return publish(final_path, partial) if ffprobe(partial) else None


def salvage(partial, final_path):
    """Remux what a killed recording left into a regular MP4. Returns the final path or None."""
    if not os.path.exists(partial) or os.path.getsize(partial) == 0:
        return None
    tmp = partial + ".remux.mp4"
    cut = first_damaged_pts(partial)
    # An input -to stops reading before the damaged frame, for every stream alike. It keeps a packet
    # stamped exactly at the limit, so the limit sits a millisecond earlier: far less than one frame.
    trim = ["-to", f"{cut - 0.001:.6f}"] if cut is not None and cut > 0.001 else []
    if trim:
        log(f"salvage: dropping the damaged tail from {cut:.3f}s")
    try:
        r = run_child(
            ["ffmpeg", "-nostdin", "-v", "error", "-y", *trim, "-i", partial, "-map", "0", "-c", "copy",
             "-movflags", "+faststart", tmp],
            timeout=600, text=True)
    except (OSError, subprocess.SubprocessError) as e:
        log("salvage failed to run ffmpeg:", e)
        return keep_as_is(partial, final_path)
    if r.returncode != 0 or ffprobe(tmp) is None:
        log("salvage failed:", r.stderr.strip()[-400:])
        try:
            os.unlink(tmp)
        except OSError:
            pass
        return keep_as_is(partial, final_path)
    saved = publish(final_path, tmp)
    os.unlink(partial)
    return saved


# ---------------------------------------------------------------- thumbnails


def file_sig(path):
    st = os.stat(path)
    # Mirrors the bar's `${fileSize}|${fileModified.getTime()}` so it can tell a cached entry is current.
    return f"{st.st_size}|{st.st_mtime_ns // 1_000_000}"


class ThumbCache:
    def __init__(self, directory):
        self.dir = directory
        self.index_path = os.path.join(directory, "index.json")
        self.lock_path = os.path.join(directory, ".lock")
        os.makedirs(directory, exist_ok=True)

    def _locked(self):
        lock = open(self.lock_path, "w")
        fcntl.flock(lock, fcntl.LOCK_EX)
        return lock

    def load(self):
        data = read_json(self.index_path, {})
        return data if isinstance(data, dict) else {}

    def lookup(self, index, path, sig):
        entry = index.get(path)
        if entry and entry.get("sig") == sig and os.path.exists(os.path.join(self.dir, entry.get("thumb", ""))):
            return entry
        return None

    def generate(self, path, sig):
        meta = ffprobe(path)
        if meta is None:
            return {"sig": sig, "thumb": "", "durationMs": 0, "broken": True}
        name = hashlib.md5(f"{path}|{sig}".encode()).hexdigest() + ".jpg"
        out = os.path.join(self.dir, name)
        seconds = meta["durationMs"] / 1000
        # Past the first second the panel that started the recording has usually closed.
        at = 0 if seconds < 2 else min(max(1.0, seconds * 0.1), 5.0)
        # Dot-prefixed so a concurrent prune never mistakes it for an orphaned thumbnail.
        tmp = os.path.join(self.dir, f".{name}.{os.getpid()}.jpg")
        cmd = ["ffmpeg", "-nostdin", "-v", "error", "-threads", "1", "-ss", f"{at:.3f}", "-i", path,
               "-frames:v", "1", "-vf", f"scale={THUMB_WIDTH}:-2:flags=bilinear", "-q:v", "5", "-y", tmp]
        try:
            r = run_child(cmd, timeout=60)
            if r.returncode != 0 or not os.path.exists(tmp):
                # A seek past the last keyframe of a short clip yields nothing; take the first frame.
                cmd[cmd.index("-ss") + 1] = "0"
                r = run_child(cmd, timeout=60)
            if r.returncode != 0 or not os.path.exists(tmp):
                return {"sig": sig, "thumb": "", "durationMs": meta["durationMs"], "broken": False}
            os.replace(tmp, out)
        except (OSError, subprocess.SubprocessError):
            try:
                os.unlink(tmp)
            except OSError:
                pass
            return {"sig": sig, "thumb": "", "durationMs": meta["durationMs"], "broken": False}
        finally:
            if os.path.exists(tmp):
                os.unlink(tmp)
        return {"sig": sig, "thumb": name, "durationMs": meta["durationMs"],
                "width": meta["width"], "height": meta["height"]}

    def store(self, updates):
        with self._locked():
            index = self.load()
            index.update(updates)
            self._prune(index)
            atomic_write_json(self.index_path, index)

    def prune(self):
        with self._locked():
            index = self.load()
            self._prune(index)
            atomic_write_json(self.index_path, index)

    def _prune(self, index):
        for path in [p for p in index if not os.path.exists(p)]:
            del index[path]
        for path, entry in list(index.items()):
            try:
                if entry.get("sig") != file_sig(path):
                    del index[path]
            except OSError:
                del index[path]
        keep = {e.get("thumb") for e in index.values()}
        for name in os.listdir(self.dir):
            if THUMB_NAME_RE.match(name) and name not in keep:
                try:
                    os.unlink(os.path.join(self.dir, name))
                except OSError:
                    pass

    def line(self, path, entry):
        return {"path": path, "sig": entry.get("sig", ""),
                "thumb": os.path.join(self.dir, entry["thumb"]) if entry.get("thumb") else "",
                "durationMs": entry.get("durationMs", 0), "broken": bool(entry.get("broken"))}


def cmd_thumbs(args):
    cache = ThumbCache(args.cache or cache_dir())

    def stop(_sig, _frm):
        # Closing the inventory must not leave decoders running behind it.
        for proc in list(CHILDREN):
            try:
                proc.kill()
            except OSError:
                pass
        os._exit(0)

    signal.signal(signal.SIGTERM, stop)
    index = cache.load()
    todo = []
    for path in args.paths:
        try:
            sig = file_sig(path)
        except OSError:
            continue
        hit = cache.lookup(index, path, sig)
        if hit:
            print(json.dumps(cache.line(path, hit)), flush=True)
        else:
            todo.append((path, sig))

    updates = {}
    if todo:
        with ThreadPoolExecutor(max_workers=max(1, args.jobs)) as pool:
            futures = {pool.submit(cache.generate, p, s): p for p, s in todo}
            for fut in as_completed(futures):
                path = futures[fut]
                entry = fut.result()
                updates[path] = entry
                print(json.dumps(cache.line(path, entry)), flush=True)
    if updates or args.prune:
        cache.store(updates)
    return 0


# ---------------------------------------------------------------- gsr IPC


def gsr_request(sock_path, name, data=None, timeout=5.0):
    """One JSON request over gsr's -ipc socket. Returns (ok, data)."""
    payload = {"id": 1, "name": name}
    if data is not None:
        payload["data"] = data
    try:
        with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as s:
            s.settimeout(timeout)
            s.connect(sock_path)
            s.sendall((json.dumps(payload) + "\n").encode())
            buf = b""
            while b"\n" not in buf:
                chunk = s.recv(4096)
                if not chunk:
                    break
                buf += chunk
        reply = json.loads(buf.decode().strip() or "{}")
    except (OSError, ValueError) as e:
        return False, str(e)
    return reply.get("result") == "ok", reply.get("data")


# ---------------------------------------------------------------- the recording


class Recorder:
    def __init__(self, args):
        self.args = args
        self.state_path = args.state
        # Beside the state file in $XDG_RUNTIME_DIR: per-user, and gsr itself only lets its owner in.
        self.sock_path = os.path.splitext(args.state)[0] + ".sock"
        self.session = f"{int(time.time() * 1000)}-{os.getpid()}"
        self.state = "starting"
        self.final = ""
        self.partial = ""
        self.proc = None
        self.acc = 0.0           # active seconds before the current segment
        self.seg_start = None    # monotonic start of the current recording segment
        self.stop_reason = ""
        self.error = ""
        self.error_kind = ""
        self.gpu = ""
        self.encoder = ""
        self.fps_live = 0
        self.stderr_tail = []
        self._stderr_buf = b""
        self.pending = []
        self.extra = {}

    # -- state

    def active_ms(self):
        total = self.acc
        if self.state == "recording" and self.seg_start is not None:
            total += mono() - self.seg_start
        return int(total * 1000)

    def write(self):
        payload = {
            "v": 1, "session": self.session, "state": self.state, "pid": os.getpid(),
            "gsrPid": self.proc.pid if self.proc else 0,
            "monitor": self.args.monitor, "fps": self.args.fps,
            "width": self.args.width, "height": self.args.height,
            "audio": self.args.audio, "mic": self.args.mic,
            "path": self.final, "activeMs": self.active_ms(),
            "gpu": self.gpu, "encoder": self.encoder,
            "error": self.error, "errorKind": self.error_kind,
            "writtenAt": int(time.time() * 1000),
        }
        payload.update(self.extra)
        atomic_write_json(self.state_path, payload)

    def fail(self, kind, message, notify_title="Recording failed"):
        self.state = "error"
        self.error_kind = kind
        self.error = message
        log(f"error ({kind}):", message)
        self.write()
        notify(notify_title, message, urgency=1)
        return 1

    # -- gsr output

    def read_stderr(self):
        try:
            chunk = os.read(self.proc.stderr.fileno(), 65536)
        except OSError:
            chunk = b""
        if not chunk:
            return False
        self._stderr_buf += chunk
        while b"\n" in self._stderr_buf:
            raw, self._stderr_buf = self._stderr_buf.split(b"\n", 1)
            self.on_line(raw.decode(errors="replace").rstrip())
        return True

    def on_line(self, line):
        if not line:
            return
        m = re.search(r"update fps: (\d+)", line)
        if m:
            self.fps_live = int(m.group(1))
            return
        log("gsr:", line)
        self.stderr_tail = (self.stderr_tail + [line])[-12:]
        m = re.search(r'connected to (/dev/dri/card\d+)', line)
        if m:
            self.gpu = gpu_vendor(m.group(1))
        m = re.search(r"\[(\w+_(?:vaapi|nvenc|vulkan|v4l2m2m)|libx264|libopenh264)\s*@", line)
        if m:
            self.encoder = m.group(1)

    def gsr_error_text(self):
        tail = self.stderr_tail
        last = max((i for i, l in enumerate(tail) if "error:" in l), default=-1)
        if last < 0:
            return tail[-1] if tail else "gpu-screen-recorder exited unexpectedly"
        text = tail[last].split("error:", 1)[1].strip()
        # "display X not found, expected one of:" lists its answer on the indented lines below.
        if text.endswith(":"):
            more = []
            for l in tail[last + 1:]:
                if not l[:1].isspace():
                    break
                more.append(" ".join(l.split()))
            if more:
                text += " " + ", ".join(more)
        return text

    def classify(self, text):
        t = text.lower()
        if any(k in t for k in ("no space", "enospc", "disk full")):
            return "space"
        if any(k in t for k in ("codec", "encod", "vaapi", "nvenc", "va-api")):
            return "encoder"
        if any(k in t for k in ("monitor", "display", "capture", "kms", "drm", "egl", "wayland", "portal")):
            return "capture"
        if "permission" in t:
            return "permission"
        return "backend"

    # -- lifecycle

    def preflight(self):
        if not shutil.which("gpu-screen-recorder"):
            return self.fail("dependency", "gpu-screen-recorder is not installed", "Screen recorder unavailable")
        if not shutil.which("ffprobe") or not shutil.which("ffmpeg"):
            return self.fail("dependency", "ffmpeg is not installed", "Screen recorder unavailable")
        out_dir = self.args.dir or videos_dir()
        try:
            os.makedirs(out_dir, exist_ok=True)
        except OSError as e:
            return self.fail("permission", f"Cannot create {out_dir}: {e.strerror}")
        if not os.access(out_dir, os.W_OK | os.X_OK):
            return self.fail("permission", f"{out_dir} is not writable")
        free = shutil.disk_usage(out_dir).free
        if free < MIN_START_FREE:
            return self.fail("space", f"Only {fmt_size(free)} free in {out_dir}", "Not enough disk space")
        stamp = datetime.now().strftime("%Y-%m-%d_%H-%M-%S")
        self.final = unique_path(out_dir, f"Recording_{stamp}.mp4")
        self.partial = partial_of(self.final)
        return 0

    def gsr_argv(self):
        audio = []
        if self.args.audio and self.args.mic:
            audio = ["-a", "default_output|default_input"]
        elif self.args.audio:
            audio = ["-a", "default_output"]
        elif self.args.mic:
            audio = ["-a", "default_input"]
        if audio:
            audio += ["-ac", "aac", "-ab", "160"]
        return [
            "gpu-screen-recorder",
            "-w", self.args.monitor,
            "-f", str(self.args.fps),
            "-fm", "vfr",
            "-k", "h264",
            "-encoder", "gpu",
            "-fallback-cpu-encoding", "no",
            "-bm", "qp",
            "-q", "very_high",
            "-cr", "limited",
            "-keyint", "2",
            "-cursor", "yes",
            "-c", "mp4",
            "-write-first-frame-ts", "yes",
            "-ipc", self.sock_path,
            "-v", "yes",
            *audio,
            "-o", self.partial,
        ]

    def spawn(self):
        try:
            os.unlink(self.sock_path)
        except FileNotFoundError:
            pass
        argv = self.gsr_argv()
        env = gsr_env(self.args.monitor)
        log("exec:", " ".join(argv))
        try:
            self.proc = subprocess.Popen(argv, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                                         stderr=subprocess.PIPE, env=env)
        except OSError as e:
            return self.fail("dependency", f"Cannot start gpu-screen-recorder: {e.strerror}")
        os.set_blocking(self.proc.stderr.fileno(), False)
        return 0

    def wait_first_frame(self):
        stamp = self.partial + ".ts"
        deadline = mono() + FIRST_FRAME_TIMEOUT
        while mono() < deadline:
            if os.path.exists(stamp):
                try:
                    with open(stamp, encoding="utf-8") as f:
                        lines = f.read().split("\n")
                    first_mono = int(lines[1].split()[0]) / 1e6
                except (OSError, IndexError, ValueError):
                    time.sleep(0.02)
                    continue
                try:
                    os.unlink(stamp)
                except OSError:
                    pass
                return first_mono
            if self.proc.poll() is not None:
                self.drain()
                return None
            r, _, _ = select.select([self.proc.stderr], [], [], 0.03)
            if r:
                self.read_stderr()
            if self.pending and any(s in (signal.SIGINT, signal.SIGTERM) for s in self.pending):
                self.stop_reason = "cancelled"
                return None
        return None

    def drain(self):
        while self.proc and self.proc.stderr and self.read_stderr():
            pass

    def handle_signals(self):
        queued, self.pending = self.pending, []
        for sig in queued:
            if sig == signal.SIGHUP:
                self.write()
            elif sig == signal.SIGUSR1 and self.state == "recording":
                self.set_paused(True)
            elif sig == signal.SIGUSR2 and self.state == "paused":
                self.set_paused(False)
            elif sig in (signal.SIGINT, signal.SIGTERM) and self.state in ("recording", "paused"):
                self.stop_reason = self.stop_reason or "user"
                return True
        return False

    def set_paused(self, paused):
        ok, data = gsr_request(self.sock_path, "set-paused", paused)
        if not ok:
            # Only this process's own child: never a global pkill.
            log("IPC set-paused failed, signalling gsr:", data)
            try:
                os.kill(self.proc.pid, signal.SIGUSR2)
            except OSError as e:
                log("cannot signal gsr:", e)
                return
        now = mono()
        if paused:
            self.acc += now - self.seg_start
            self.seg_start = None
            self.state = "paused"
        else:
            self.seg_start = now
            self.state = "recording"
        self.write()

    def loop(self):
        wake_r, wake_w = os.pipe()
        os.set_blocking(wake_w, False)
        signal.set_wakeup_fd(wake_w)
        next_space_check = mono() + SPACE_CHECK_SECONDS
        try:
            while True:
                if self.handle_signals():
                    return "stop"
                if self.proc.poll() is not None:
                    self.drain()
                    return "exited"
                timeout = max(0.0, next_space_check - mono())
                r, _, _ = select.select([self.proc.stderr, wake_r], [], [], timeout)
                if wake_r in r:
                    try:
                        os.read(wake_r, 512)
                    except BlockingIOError:
                        pass
                if self.proc.stderr in r and not self.read_stderr():
                    # EOF: gsr is gone or going; reap it below.
                    self.proc.wait()
                if mono() >= next_space_check:
                    next_space_check = mono() + SPACE_CHECK_SECONDS
                    try:
                        free = shutil.disk_usage(os.path.dirname(self.final)).free
                    except OSError:
                        free = MIN_RUN_FREE
                    if free < MIN_RUN_FREE:
                        log(f"only {fmt_size(free)} left, stopping")
                        self.stop_reason = "space"
                        return "stop"
        finally:
            signal.set_wakeup_fd(-1)
            os.close(wake_r)
            os.close(wake_w)

    def stop(self):
        active = self.active_ms()
        if self.state == "recording":
            self.acc += mono() - self.seg_start
            self.seg_start = None
        self.state = "finalizing"
        self.write()
        ok, data = gsr_request(self.sock_path, "stop", timeout=STOP_TIMEOUT)
        if not ok:
            log("IPC stop failed, sending SIGINT to gsr:", data)
            try:
                os.kill(self.proc.pid, signal.SIGINT)
            except OSError:
                pass
        try:
            self.wait_proc(STOP_TIMEOUT)
        except subprocess.TimeoutExpired:
            log("gsr did not finish saving; killing it")
            self.proc.kill()
            self.proc.wait()
        self.drain()
        return active

    def wait_proc(self, timeout):
        deadline = mono() + timeout
        while self.proc.poll() is None:
            if mono() > deadline:
                raise subprocess.TimeoutExpired(self.proc.args, timeout)
            r, _, _ = select.select([self.proc.stderr], [], [], 0.2)
            if r:
                self.read_stderr()

    def finish(self, clean):
        """Publish the partial under its final name and report it."""
        meta = ffprobe(self.partial) if clean else None
        saved = None
        recovered = False
        if meta is not None:
            saved = publish(self.final, self.partial)
        else:
            saved = salvage(self.partial, self.final)
            recovered = saved is not None
            meta = ffprobe(saved) if saved else None
        for leftover in (self.partial, self.partial + ".ts"):
            try:
                os.unlink(leftover)
            except OSError:
                pass
        if not saved or meta is None:
            return None
        self.final = saved
        thumb = ""
        try:
            cache = ThumbCache(cache_dir())
            sig = file_sig(saved)
            entry = cache.generate(saved, sig)
            cache.store({saved: entry})
            thumb = cache.line(saved, entry)["thumb"]
        except OSError as e:
            log("thumbnail failed:", e)
        size = os.path.getsize(saved)
        self.extra = {"durationMs": meta["durationMs"], "size": size, "thumb": thumb,
                      "recovered": recovered, "stopReason": self.stop_reason}
        return {"meta": meta, "size": size, "thumb": thumb, "recovered": recovered}

    def run(self):
        self.write()
        if self.preflight():
            return 1
        if self.spawn():
            return 1
        first = self.wait_first_frame()
        if first is None:
            if self.proc.poll() is None:
                try:
                    os.kill(self.proc.pid, signal.SIGINT)
                    self.proc.wait(timeout=10)
                except (OSError, subprocess.TimeoutExpired):
                    self.proc.kill()
                    self.proc.wait()
            self.drain()
            for leftover in (self.partial, self.partial + ".ts"):
                try:
                    os.unlink(leftover)
                except OSError:
                    pass
            if self.stop_reason == "cancelled":
                self.state = "error"
                self.error, self.error_kind = "Recording cancelled before it started", "cancelled"
                self.write()
                return 0
            text = self.gsr_error_text() if self.stderr_tail else "Capture did not start in time"
            return self.fail(self.classify(text), text)

        # The segment starts at gsr's own first-frame stamp, so the timer counts what the file holds.
        self.seg_start = first
        self.state = "recording"
        self.write()
        notify("Recording started", self.summary_line(), quiet=True)

        outcome = self.loop()
        if outcome == "stop":
            self.stop()
            clean = self.proc.returncode == 0
        else:
            clean = False
            if self.state == "recording":
                self.acc += mono() - self.seg_start
                self.seg_start = None
            self.state = "finalizing"
            self.write()
            self.stop_reason = "crashed"

        crash_text = "" if clean else self.gsr_error_text()
        result = self.finish(clean)
        if result is None:
            text = crash_text or "The recording could not be finalised"
            return self.fail(self.classify(text), text)

        self.state = "saved"
        if not clean:
            self.error_kind = self.classify(crash_text)
            self.error = crash_text
        self.write()
        name = os.path.basename(self.final)
        body = f"{name} · {fmt_duration(result['meta']['durationMs'])} · {fmt_size(result['size'])}"
        if self.stop_reason == "space":
            notify("Recording stopped: disk almost full", body, open_path=self.final, image=result["thumb"])
        elif result["recovered"]:
            notify("Recording interrupted — saved what was captured",
                   f"{body}\n{crash_text}", open_path=self.final, image=result["thumb"])
        else:
            notify("Recording saved", body, open_path=self.final, image=result["thumb"])
        return 0

    def summary_line(self):
        parts = [self.args.monitor, f"{self.args.width}×{self.args.height}", f"{self.args.fps} fps"]
        if self.args.audio:
            parts.append("system audio")
        if self.args.mic:
            parts.append("microphone")
        return " · ".join(parts)


def monitor_card(monitor):
    """The DRM card a connector belongs to ("card1" for eDP-1 here), or "" when sysfs does not say."""
    for path in sorted(glob.glob(f"/sys/class/drm/card*-{glob.escape(monitor)}")):
        return os.path.basename(path).split("-", 1)[0]
    return ""


def mesa_egl_vendor():
    for d in ("/etc/glvnd/egl_vendor.d", "/usr/share/glvnd/egl_vendor.d"):
        for path in sorted(glob.glob(os.path.join(d, "*mesa*.json"))):
            return path
    return ""


def gsr_env(monitor):
    """gsr's environment. Capture and encoding run on the GPU the monitor is wired to; on a hybrid
    laptop libglvnd would still load the NVIDIA EGL vendor while enumerating, opening /dev/nvidia*
    and keeping the discrete GPU awake for the whole recording. A monitor on a non-NVIDIA GPU gets
    Mesa's EGL vendor only, which is all gsr uses there."""
    env = dict(os.environ)
    card = monitor_card(monitor)
    if card and gpu_vendor(card) not in ("", "NVIDIA") and "__EGL_VENDOR_LIBRARY_FILENAMES" not in env:
        mesa = mesa_egl_vendor()
        if mesa:
            env["__EGL_VENDOR_LIBRARY_FILENAMES"] = mesa
    return env


def gpu_vendor(card):
    try:
        with open(f"/sys/class/drm/{os.path.basename(card)}/device/vendor", encoding="utf-8") as f:
            vendor = f.read().strip()
    except OSError:
        return ""
    return {"0x8086": "Intel", "0x10de": "NVIDIA", "0x1002": "AMD"}.get(vendor, vendor)


def cmd_run(args):
    rec = Recorder(args)

    def on_signal(sig, _frm):
        rec.pending.append(sig)

    for sig in (signal.SIGINT, signal.SIGTERM, signal.SIGUSR1, signal.SIGUSR2, signal.SIGHUP):
        signal.signal(sig, on_signal)
    try:
        return rec.run()
    except Exception as e:  # noqa: BLE001 — anything unexpected must still leave a final state
        log("helper crashed:", repr(e))
        if rec.proc and rec.proc.poll() is None:
            try:
                os.kill(rec.proc.pid, signal.SIGINT)
                rec.proc.wait(timeout=STOP_TIMEOUT)
            except (OSError, subprocess.TimeoutExpired):
                rec.proc.kill()
        return rec.fail("backend", f"Recorder helper failed: {e}")
    finally:
        try:
            os.unlink(rec.sock_path)
        except OSError:
            pass


# ---------------------------------------------------------------- reap / rescue / probe


def cmd_reap(args):
    """ExecStopPost: the helper is gone. Settle a state it left live and keep what was captured."""
    state = read_json(args.state, {})
    if state.get("state") not in LIVE_STATES:
        return 0
    final = state.get("path", "")
    saved = salvage(partial_of(final), final) if final else None
    state["state"] = "saved" if saved else "error"
    state["errorKind"] = "crashed"
    state["error"] = "The recorder stopped unexpectedly"
    if saved:
        state["path"] = saved
        meta = ffprobe(saved) or {}
        state["durationMs"] = meta.get("durationMs", 0)
        state["size"] = os.path.getsize(saved)
        state["recovered"] = True
        notify("Recording interrupted — saved what was captured", os.path.basename(saved), open_path=saved)
    else:
        notify("Recording failed", state["error"])
    state["writtenAt"] = int(time.time() * 1000)
    atomic_write_json(args.state, state)
    return 0


def unit_active():
    try:
        r = subprocess.run(["systemctl", "--user", "is-active", "--quiet", UNIT], timeout=5)
    except (OSError, subprocess.SubprocessError):
        return False
    return r.returncode == 0


def find_partials(directory):
    try:
        names = os.listdir(directory)
    except OSError:
        return []
    return sorted(os.path.join(directory, n) for n in names if PARTIAL_RE.match(n))


def cmd_rescue(args):
    if unit_active():
        return 0
    if not shutil.which("ffmpeg") or not shutil.which("ffprobe"):
        # Nothing can be said about them, least of all that they are beyond help.
        return 0
    directory = args.dir or videos_dir()
    for partial in find_partials(directory):
        final = os.path.join(directory, PARTIAL_RE.match(os.path.basename(partial)).group(1))
        saved = salvage(partial, final)
        if saved:
            print(json.dumps({"path": saved}), flush=True)
            notify("Recovered an interrupted recording", os.path.basename(saved), open_path=saved)
        else:
            log("unrecoverable partial removed:", partial)
            try:
                os.unlink(partial)
            except OSError:
                pass
        try:
            os.unlink(partial + ".ts")
        except OSError:
            pass
    return 0


def cmd_probe(args):
    gsr = shutil.which("gpu-screen-recorder")
    version = ""
    if gsr:
        try:
            version = subprocess.run([gsr, "--version"], capture_output=True, text=True, timeout=5).stdout.strip()
        except (OSError, subprocess.SubprocessError):
            pass
    directory = videos_dir()
    missing = [name for name in ("gpu-screen-recorder", "ffmpeg", "ffprobe", "systemd-run", "gdbus")
               if not shutil.which(name)]
    print(json.dumps({
        "gsr": bool(gsr), "gsrVersion": version, "missing": missing,
        "trash": bool(shutil.which("gio")), "clipboard": bool(shutil.which("wl-copy")),
        "videosDir": directory, "cacheDir": cache_dir(),
        "partials": find_partials(directory), "unitActive": unit_active(),
    }))
    return 0


def main():
    p = argparse.ArgumentParser(prog="screen-recorder.py")
    sub = p.add_subparsers(dest="cmd", required=True)

    r = sub.add_parser("run")
    r.add_argument("--state", required=True)
    r.add_argument("--monitor", required=True)
    r.add_argument("--width", type=int, default=0)
    r.add_argument("--height", type=int, default=0)
    r.add_argument("--fps", type=int, default=60)
    r.add_argument("--audio", type=int, default=1)
    r.add_argument("--mic", type=int, default=0)
    r.add_argument("--dir", default="")

    rp = sub.add_parser("reap")
    rp.add_argument("--state", required=True)

    rs = sub.add_parser("rescue")
    rs.add_argument("--dir", default="")

    t = sub.add_parser("thumbs")
    t.add_argument("--cache", default="")
    t.add_argument("--jobs", type=int, default=THUMB_JOBS)
    t.add_argument("--prune", action="store_true")
    t.add_argument("paths", nargs="*")

    sub.add_parser("probe")

    args = p.parse_args()
    if args.cmd == "run":
        args.audio = bool(args.audio)
        args.mic = bool(args.mic)
        return cmd_run(args)
    return {"reap": cmd_reap, "rescue": cmd_rescue, "thumbs": cmd_thumbs, "probe": cmd_probe}[args.cmd](args)


if __name__ == "__main__":
    sys.exit(main())
