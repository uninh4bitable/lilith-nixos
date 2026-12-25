# Zen, Nuvio, SONE and both Discords start in the session.
{ pkgs, specialArgs }:
import ./machine.nix {
  inherit pkgs specialArgs;
  name = "apps";
  node = {
    services.displayManager.autoLogin = { enable = true; user = specialArgs.user; };
    virtualisation.memorySize = pkgs.lib.mkForce 6144;
  };
  testScript = ''
    wait_for_session()
    # No network in here: a window is all they can show. Discord shows none before it has reached its
    # server, so there it is enough that it gets as far as asking for it.
    window = "lilithctl activewindow"
    for number, (name, sign) in enumerate([
        ("zen-browser", f"{window} | grep -qi zen"),
        ("nuvio", f"{window} | grep -qi nuvio"),
        ("sone", f"{window} | grep -qi sone"),
        ("discord", "journalctl --user -u try-discord | grep -q https://discord.com/app"),
        # It opens the browser for the login at once, over its own window.
        ("discord-phoenix", "lilithctl state | grep -q com.discord.libdiscord && journalctl --user -u try-discord-phoenix | grep -q \"first screen (login)\""),
    ], 1):
        with subtest(f"{name} starts"):
            machine.succeed(as_user(f"systemd-run --user --collect --unit=try-{name} {name}"))
            try:
                machine.wait_until_succeeds(as_user(sign), timeout=45)
                machine.sleep(5)
                machine.succeed(as_user(f"systemctl --user is-active try-{name}"))
                # Without its native parts Nuvio opens as always, and then plays nothing.
                machine.fail(as_user(f"journalctl --user -u try-{name} | grep -E \"UnsatisfiedLink|cannot open shared object|SDL2 not found\""))
            finally:
                print(machine.execute(as_user(window))[1])
                print(machine.execute(as_user(f"journalctl --user -u try-{name} --no-pager | tail -15"))[1])
                machine.screenshot(f"{number}-{name}")
            machine.execute(as_user(f"systemctl --user stop try-{name}"))

    with subtest("Phoenix found the keyring"):
        machine.succeed(as_user("journalctl --user -u oo7-daemon | grep -q com.discord.libdiscord"))
  '';
}
