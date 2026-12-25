# CUPS is only there while a USB printer is, and knows the model.
{ pkgs, specialArgs }:
import ./machine.nix {
  inherit pkgs specialArgs;
  name = "printer";
  node = {
    services.displayManager.sddm.enable = pkgs.lib.mkForce false;
    # CUPS runs no driver that is not root's, and the store of the host may be a user's.
    virtualisation.useNixStoreImage = true;
  };
  testScript = ''
    machine.wait_for_unit("multi-user.target")
    with subtest("CUPS sleeps until there is a printer"):
        machine.fail("systemctl is-active cups.service")
        machine.fail("systemctl is-active cups.socket")
        # printer.target goes when nothing wants it: this stands for the device that udev would add.
        machine.succeed("systemd-run --unit=fake-printer -p Wants=printer.target sleep infinity")
        machine.wait_until_succeeds("systemctl is-active cups.socket", timeout=20)
        machine.succeed("lpinfo -m | grep 'gutenprint.5.3://bjc-PIXMA-G2000/expert'")
        print(machine.succeed("ls -l /var/lib/cups/path/share/cups/usb/"))
        machine.succeed("grep -Rq '0x04a9 0x183a unidir' /var/lib/cups/path/share/cups/usb/")
        machine.succeed("lpadmin -p test -v file:///dev/null -m gutenprint.5.3://bjc-PIXMA-G2000/expert -E -o PageSize=Letter && lpstat -p test")
        print(machine.succeed("journalctl -u birthday-printer -u cups --no-pager | tail -15"))
        machine.succeed("systemctl stop fake-printer")
        machine.wait_until_fails("systemctl is-active cups.service", timeout=30)
        machine.fail("systemctl is-active cups.socket")
  '';
}
