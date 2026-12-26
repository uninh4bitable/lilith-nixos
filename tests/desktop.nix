# Login screen, session, services, keys, panels and the lock screen. The pictures are in result/.
{ pkgs, specialArgs }:
import ./machine.nix {
  inherit pkgs specialArgs;
  name = "desktop";
  testScript = ''
    machine.wait_for_unit("display-manager.service")
    machine.wait_until_succeeds("pgrep -f [s]ddm-greeter", timeout=120)
    machine.sleep(8)
    machine.screenshot("1-login")
    machine.send_chars("birthday\n")

    wait_for_session()
    machine.sleep(6)
    machine.screenshot("2-desktop")

    with subtest("the GPU serves Lilith first, and it keeps no capability"):
        machine.succeed("${pkgs.libcap}/bin/getcap /run/wrappers/bin/lilith | grep -q cap_sys_nice")
        machine.succeed("grep -q '^CapPrm:.*0000000000000000' /proc/$(pgrep -x lilith)/status")
        machine.succeed("grep -q '^CapAmb:.*0000000000000000' /proc/$(pgrep -x birthday-shell | head -n1)/status")

    with subtest("services"):
        for unit in ["birthday", "birthday-idle", "birthday-display", "hyprpolkitagent", "xdg-desktop-portal", "pipewire", "wireplumber"]:
            print(unit, machine.execute(as_user(f"systemctl --user is-active {unit}"))[1])
        for unit in ["birthday", "birthday-idle", "birthday-display"]:
            machine.succeed(as_user(f"systemctl --user is-active {unit}"))
        print(machine.succeed(as_user("systemctl --user --failed --no-pager; systemctl --failed --no-pager")))
        machine.fail(as_user("systemctl --user --failed --no-legend | grep ."))

    with subtest("the sound runs before everything else"):
        machine.succeed(as_user("systemctl --user start pipewire wireplumber"))
        machine.wait_until_succeeds("for t in /proc/$(pgrep -x pipewire)/task/*; do chrt -p ''${t##*/}; done | grep -q SCHED_RR", timeout=20)

    with subtest("files open"):
        for kind, program in [("video/mp4", "mpv"), ("image/png", "imv"), ("application/pdf", "zen"), ("inode/directory", "thunar")]:
            machine.succeed(as_user(f"xdg-mime query default {kind} | grep -q ^{program}"))

    with subtest("the reminders do not fill the journal"):
        machine.succeed(as_user("systemctl --user start birthday-reminders"))
        machine.fail("journalctl -b --no-pager | grep 'Finished Says which events are due'")

    with subtest("no program is missing"):
        for name in "lilithctl birthdayctl birthday-audio birthday-caffeine birthday-parasite mpvpaper matugen magick ffmpeg ffprobe socat wl-copy wl-paste cliphist grim slurp imv notify-send playerctl brightnessctl pavucontrol pactl paplay python3 jq curl gsettings busctl xdg-open pgrep pkill setsid gpu-screen-recorder gamemoded cava nmcli bluetoothctl fcitx5 thunar ghostty zen-browser sone discord nuvio fastfetch starship fzf eza bat ugrep".split():
            status, _ = machine.execute(as_user(f"command -v {name}"))
            if status != 0:
                raise Exception(f"{name} is missing")

    with subtest("keys"):
        machine.send_key("meta_l-x")
        machine.wait_until_succeeds("pgrep -f [g]hostty", timeout=60)
        machine.sleep(12)
        machine.screenshot("3-terminal")
        machine.send_key("meta_l-r")
        machine.sleep(4)
        machine.screenshot("4-launcher")
        machine.send_key("esc")
        machine.sleep(2)
        machine.send_key("meta_l-n")
        machine.wait_until_succeeds("pgrep -f [t]hunar", timeout=60)
        machine.sleep(8)
        machine.screenshot("5-thunar")
        machine.send_key("meta_l-comma")
        machine.sleep(4)
        machine.screenshot("6-settings")
        machine.send_key("esc")

    with subtest("the lock opens with the password and with nothing else"):
        locked = "pgrep -f '[b]irthday-shell lock'"
        machine.fail(locked)
        machine.succeed("loginctl lock-sessions")
        machine.wait_until_succeeds(locked, timeout=20)
        machine.sleep(5)
        machine.screenshot("7-locked")
        machine.send_chars("wrong\n")
        machine.sleep(6)
        machine.succeed(locked)
        machine.screenshot("8-refused")
        machine.send_chars("birthday\n")
        machine.wait_until_fails(locked, timeout=20)
        machine.sleep(3)
        machine.screenshot("9-unlocked")

    print(machine.succeed(f"cat /home/{user}/.local/state/lilith/session.log | tail -60"))
    print(machine.succeed("journalctl -b -p warning --no-pager | tail -80"))
    print(machine.succeed("free -m; ps -eo rss,args --sort=-rss | head -25 | cut -c1-140"))
  '';
}
