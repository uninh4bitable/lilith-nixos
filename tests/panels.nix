# The look of the owner on a clean home: Real Wall and the settings. Then a picture of what every key opens.
{ pkgs, specialArgs }:
import ./machine.nix {
  inherit pkgs specialArgs;
  name = "panels";
  node.services.displayManager.autoLogin = { enable = true; user = specialArgs.user; };
  testScript = ''
    import json, time

    def state():
        return json.loads(machine.succeed(as_user("lilithctl state | head -n1")))

    wait_for_session()
    machine.sleep(10)
    machine.screenshot("00-desktop")

    with subtest("Real Wall is on"):
        wall = state()["realwall"]
        print(wall)
        assert wall["on"] and wall["object"] == "eye" and wall["spin"], wall

    with subtest("the look is the owner's"):
        theme = json.loads(machine.succeed(f"cat /home/{user}/.cache/birthday/app-theme.json"))
        assert theme["accent"] == "#8c001aff" and theme["font"] == "Gallant Raster Term", theme["accent"]
        machine.succeed(f"grep -q 'accent = #8c001aff' /home/{user}/.config/lilith/palette")
        look = machine.succeed(as_user("systemd-run --user --quiet --pipe --wait gsettings list-recursively org.gnome.desktop.interface"))
        print(look)
        for name in ["BirthdayShell", "Birthday-Parasite", "prefer-dark"]:
            assert name in look, name
        machine.succeed("tr '\\0' '\\n' < /proc/$(pgrep -x lilith)/environ | grep -qx XCURSOR_THEME=Birthday-Parasite")
        machine.succeed(f"grep -q cinema /home/{user}/.config/birthday/display.json")

    with subtest("what the keys open"):
        for number, (name, key) in enumerate([
            ("launcher", "meta_l-r"), ("wallpaper", "meta_l-w"), ("music", "meta_l-z"), ("volume", "meta_l-u"),
            ("clipboard", "meta_l-v"), ("notifications", "meta_l-kp_subtract"), ("screenshots", "meta_l-s"), ("wifi", "meta_l-i"),
            ("bluetooth", "meta_l-e"), ("timer", "meta_l-shift-t"), ("calendar", "meta_l-c"), ("settings", "meta_l-comma"),
            ("keys", "meta_l-slash"),
        ], 1):
            machine.send_key(key)
            # With the settings of the owner a panel closes after two seconds.
            time.sleep(1.3)
            machine.screenshot(f"{number:02}-{name}")
            machine.send_key("esc")
            machine.sleep(1)
        machine.send_key("print")
        machine.wait_until_succeeds(f"find /home/{user} -newer /run/current-system -name '*.png' -path '*creenshot*' | grep -q .", timeout=20)
        machine.send_key("meta_l-shift-f")
        machine.sleep(8)
        machine.screenshot("14-fetch")
        machine.send_key("meta_l-shift-v")
        machine.sleep(8)
        machine.screenshot("15-visualizer")

    machine.succeed("pgrep -x lilith && pgrep -x birthday-shell")
    print(machine.succeed(as_user("journalctl --user -u birthday --no-pager | tail -25")))
  '';
}
