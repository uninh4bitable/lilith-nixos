# The keyring: nothing runs before a program asks, a secret survives, and no key is ever replaced.
{ pkgs, specialArgs }:
import ./machine.nix {
  inherit pkgs specialArgs;
  name = "keyring";
  node = {
    services.displayManager.autoLogin = { enable = true; user = specialArgs.user; };
    environment.systemPackages = [ pkgs.libsecret ];
    # As on a machine that has one.
    virtualisation.tpm.enable = true;
  };
  testScript = ''
    key = f"/home/{user}/.config/credstore.encrypted/oo7.keyring-encryption-password"
    keyrings = f"/home/{user}/.local/share/keyrings"
    running = as_user("systemctl --user is-active oo7-daemon")
    ask = as_user("timeout 40 secret-tool lookup app test")

    wait_for_session()
    machine.sleep(3)

    with subtest("nothing before a program asks"):
        machine.fail(running, "pgrep -f [o]o7-daemon", f"test -e {key}", f"test -e {keyrings}")

    with subtest("a secret is stored and read"):
        machine.succeed(as_user("printf blood | timeout 40 secret-tool store --label=test app test"))
        assert machine.succeed(ask).strip() == "blood"
        machine.succeed(running)
        print(machine.succeed(f"stat -c '%a %U %n' {key} && find {keyrings} -type f && ps -o rss,cputimes,args -C oo7-daemon"))
        machine.succeed(f"[ $(stat -c %a:%U {key}) = 600:{user} ]")
        machine.fail(f"grep -r blood {keyrings}")

    before = machine.succeed(f"sha256sum {key}")

    with subtest("it is still there for the next one"):
        machine.succeed(as_user("systemctl --user stop oo7-daemon"))
        machine.fail(running)
        assert machine.succeed(ask).strip() == "blood"
        assert before == machine.succeed(f"sha256sum {key}")

    with subtest("a keyring that lost its key gets no other"):
        machine.succeed(as_user("systemctl --user stop oo7-daemon"), f"mv {key} /root/key")
        files = machine.succeed(f"find {keyrings} -type f | xargs sha256sum")
        machine.fail(ask, f"test -e {key}")
        assert files == machine.succeed(f"find {keyrings} -type f | xargs sha256sum")
        machine.succeed(f"mv /root/key {key}", as_user("systemctl --user reset-failed oo7-daemon oo7-key || true"))
        assert machine.succeed(ask).strip() == "blood"

    print(machine.succeed("journalctl -b --no-pager | grep -i 'oo7' | cut -c1-220 | tail -40"))
  '';
}
