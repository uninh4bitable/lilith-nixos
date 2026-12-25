# The desktop as it will be installed, without the hardware of the laptop. Shared by the tests beside it.
{ pkgs, specialArgs, name, node ? { }, testScript }:
let
  inherit (specialArgs) user;
in
pkgs.testers.runNixOSTest {
  name = "lilith-${name}";
  node.specialArgs = specialArgs;
  node.pkgsReadOnly = true;
  nodes.machine = {
    imports = [ ../modules node ];
    virtualisation = {
      memorySize = 4096;
      cores = 4;
      resolution = { x = 1920; y = 1080; };
      qemu.options = [ "-vga none" "-device virtio-gpu-pci,xres=1920,yres=1080" ];
    };
    # No GPU in here.
    environment.sessionVariables = { WLR_RENDERER_ALLOW_SOFTWARE = "1"; LIBGL_ALWAYS_SOFTWARE = "1"; };
    users.users.${user}.password = "birthday";
  };
  # `[x]yz` in a pattern keeps pgrep -f from finding the shell that runs it.
  testScript = ''
    user = "${user}"

    def as_user(cmd):
        return f"su - {user} -c 'export XDG_RUNTIME_DIR=/run/user/1000; {cmd}'"

    def wait_for_session():
        machine.wait_until_succeeds("pgrep -x lilith", timeout=90)
        machine.wait_until_succeeds("pgrep -x birthday-shell", timeout=60)
        machine.wait_until_succeeds(as_user("lilithctl state"), timeout=30)

  '' + testScript;
}
