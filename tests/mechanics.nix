# What Lilith does with windows, by its keys: birth, groups, tethers, the black hole, wormholes, undo, the canvas, the wall.
{ pkgs, specialArgs }:
import ./machine.nix {
  inherit pkgs specialArgs;
  name = "mechanics";
  node.services.displayManager.autoLogin = { enable = true; user = specialArgs.user; };
  testScript = ''
    import json, time
    from typing import Any

    def state():
        return json.loads(machine.succeed(as_user("lilithctl state | head -n1")))

    def windows():
        return {w["id"]: w for w in state()["clients"]}

    def until(what, holds, seconds=15):
        end = time.time() + seconds
        while time.time() < end:
            if holds():
                return
            time.sleep(0.4)
        machine.screenshot("failed")
        raise Exception(f"not so after {seconds} s: {what}; {windows()}")

    def film(name, pictures, pause):
        for n in range(pictures):
            machine.screenshot(f"{name}-{n}")
            time.sleep(pause)

    def focused():
        return next(w["id"] for w in windows().values() if w["focused"])

    def send(*events: Any):
        qemu: Any = machine.qmp_client
        qemu.send("input-send-event", {"events": list(events)})

    def point(x, y):
        send({"type": "abs", "data": {"axis": "x", "value": x * 32767 // 1920}},
             {"type": "abs", "data": {"axis": "y", "value": y * 32767 // 1080}})
        time.sleep(0.03)

    def drag(start, end, picture=None):
        """Super and the left button, from here to there."""
        point(*start)
        time.sleep(0.4)
        held: Any = [("key", {"key": {"type": "qcode", "data": "meta_l"}}), ("btn", {"button": "left"})]
        for kind, what in held:
            send({"type": kind, "data": {**what, "down": True}})
            time.sleep(0.2)
        for n in range(1, 31):
            point(*(a + (b - a) * n // 30 for a, b in zip(start, end)))
        time.sleep(0.5)
        if picture:
            machine.screenshot(picture)
        for kind, what in reversed(held):
            send({"type": kind, "data": {**what, "down": False}})
            time.sleep(0.2)

    def middle(w):
        return (w["x"] + w["width"] / 2, w["y"] + w["height"] / 2)

    CENTRE = (960, 540)

    wait_for_session()
    machine.sleep(8)

    with subtest("windows are born"):
        machine.send_key("meta_l-x")
        until("one window", lambda: len(windows()) == 1, 60)
        film("01-birth", 3, 0.2)
        machine.sleep(5)
        machine.send_key("meta_l-n")
        until("two windows", lambda: len(windows()) == 2, 60)
        machine.sleep(5)
        machine.screenshot("02-two")
        a, b = windows()

    with subtest("groups: Super+Alt+G, F, U"):
        machine.send_key("meta_l-alt-g")
        until("a group", lambda: all(w["group"] for w in windows().values()))
        machine.send_key("meta_l-alt-f")
        until("folded", lambda: any(w["folded"] for w in windows().values()))
        machine.sleep(2)
        machine.screenshot("03-folded")
        machine.send_key("meta_l-alt-f")
        until("unfolded", lambda: not any(w["folded"] for w in windows().values()))
        machine.sleep(1)
        machine.send_key("meta_l-alt-u")
        until("no group", lambda: not all(w["group"] for w in windows().values()))
        machine.sleep(1)

    with subtest("tethers: Super+A binds, Super+Shift+A hauls"):
        first = focused()
        machine.send_key("meta_l-a")
        film("04-reach", 2, 0.5)
        machine.send_key("meta_l-tab")
        until("the other has the focus", lambda: focused() != first)
        machine.sleep(1)
        machine.send_key("meta_l-a")
        until("bound", lambda: all(w["tethers"] == 1 for w in windows().values()))
        machine.sleep(3)
        machine.screenshot("05-bound")
        before = {i: (w["x"], w["y"]) for i, w in windows().items()}
        machine.send_key("meta_l-shift-a")
        until("hauled", lambda: {i: (w["x"], w["y"]) for i, w in windows().items()} != before)
        machine.sleep(3)
        machine.screenshot("06-hauled")

    with subtest("a tether draws the other window along"):
        machine.send_key("meta_l-o")
        machine.sleep(2)
        here = focused()
        other = next(i for i in windows() if i != here)
        was = windows()
        away = 60 if was[other]["x"] > was[here]["x"] else 1860
        drag(CENTRE, (away, 540), "06-leash")
        machine.sleep(3)
        now = windows()
        assert abs(now[here]["x"] - was[here]["x"]) > 300, (was, now)
        assert (now[other]["x"], now[other]["y"]) != (was[other]["x"], was[other]["y"]), (was, now)

    with subtest("undo: Super+Ctrl+Z"):
        machine.succeed(as_user(f"lilithctl tether cut {a} || true"))
        moved = {i: (w["x"], w["y"]) for i, w in windows().items()}
        machine.send_key("meta_l-ctrl-z")
        until("undone", lambda: {i: (w["x"], w["y"]) for i, w in windows().items()} != moved)
        machine.sleep(2)

    with subtest("the black hole: Super+Shift+1 takes, Super+1 gives back"):
        gone = focused()
        machine.send_key("meta_l-shift-1")
        film("07-taken", 6, 0.35)
        until("in the abyss", lambda: windows()[gone]["abyss"] == 1)
        machine.sleep(3)
        machine.screenshot("08-gone")
        machine.send_key("meta_l-1")
        film("09-returned", 5, 0.35)
        until("out of the abyss", lambda: windows()[gone]["abyss"] == 0)
        machine.sleep(3)

    with subtest("the pupil is the hole: Super+0"):
        machine.send_key("meta_l-shift-2")
        until("stored", lambda: any(w["abyss"] == 2 for w in windows().values()))
        machine.sleep(4)
        machine.send_key("meta_l-0")
        film("10-orbit", 4, 0.8)
        machine.send_key("esc")
        machine.sleep(2)
        machine.send_key("meta_l-2")
        until("back", lambda: not any(w["abyss"] for w in windows().values()))
        machine.sleep(3)

    with subtest("wormholes: Super+Alt+W twice"):
        machine.send_key("meta_l-o")
        machine.sleep(2)
        entry, way_out = (250, 250), (1650, 850)
        for place in [entry, way_out]:
            point(*place)
            machine.sleep(1)
            machine.send_key("meta_l-alt-w")
            machine.sleep(1)
        hole = json.loads(machine.succeed(as_user("lilithctl wormhole")))["wormholes"][0]
        print(hole)
        assert hole["ends"][0] != hole["ends"][1], hole
        machine.screenshot("11-wormhole")
        traveller = focused()
        drag(CENTRE, entry, "11-at-the-entry")
        machine.sleep(3)
        machine.screenshot("11-through")
        x, y = middle(windows()[traveller])
        far = [((x - ex) ** 2 + (y - ey) ** 2) ** 0.5 for ex, ey in hole["ends"]]
        assert far[1] < far[0], (far, hole, windows())

    with subtest("the canvas: pan, zoom, home, fullscreen"):
        camera = lambda: machine.succeed(as_user("lilithctl camera"))
        home = camera()
        machine.send_key("meta_l-shift-right")
        machine.sleep(2)
        assert camera() != home, home
        machine.send_key("meta_l-minus")
        machine.sleep(2)
        machine.screenshot("12-zoomed")
        machine.send_key("meta_l-home")
        machine.sleep(2)
        machine.send_key("meta_l-f")
        until("fullscreen", lambda: any(w["fullscreen"] for w in windows().values()))
        machine.send_key("meta_l-f")
        until("not fullscreen", lambda: not any(w["fullscreen"] for w in windows().values()))

    with subtest("the wall: eye, ring, planet"):
        for thing in ["ring", "planet", "eye"]:
            # By the setting, as in the panel: the shell keeps the wall as the settings want it.
            settings = f"/home/{user}/.config/birthday/settings.json"
            machine.succeed(f"jq '.realWall.object = \"{thing}\"' {settings} > {settings}.new && chown {user} {settings}.new && mv {settings}.new {settings}")
            until(thing, lambda: state()["realwall"]["object"] == thing)
            machine.sleep(4)
            machine.screenshot(f"13-{thing}")

    with subtest("windows close: Super+Q"):
        machine.send_key("meta_l-q")
        film("14-death", 3, 0.25)
        until("one window less", lambda: len(windows()) == 1)

    machine.succeed("pgrep -x lilith && pgrep -x birthday-shell")
    machine.fail("coredumpctl list --no-pager 2>/dev/null | grep -E 'lilith|birthday'")
  '';
}
