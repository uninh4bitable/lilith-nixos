# A minimal NixOS on a disk, install.sh on it, a restart, and the whole system has to be there.
#   nix build -L .#checks.x86_64-linux.install
{ pkgs, nixpkgs, zen-browser }:
let
  # What the installation of a machine writes. Here also what lets the test in, and without what has its own test.
  hardware = pkgs.writeText "hardware-configuration.nix" ''
    { lib, modulesPath, ... }:
    {
      imports = [ (modulesPath + "/profiles/qemu-guest.nix") (modulesPath + "/testing/test-instrumentation.nix") ];
      boot.initrd.availableKernelModules = [ "virtio_pci" "virtio_blk" ];
      fileSystems."/" = { device = "/dev/disk/by-label/nixos"; fsType = "ext4"; };
      fileSystems."/boot" = { device = "/dev/disk/by-label/BOOT"; fsType = "vfat"; options = [ "fmask=0077" "dmask=0077" ]; };
      # The virtual firmware forgets its entries; the fallback path is always found.
      boot.loader.efi.canTouchEfiVariables = lib.mkForce false;
      disabledModules = [ ../../modules/apps.nix ];
      services.xserver.videoDrivers = lib.mkForce [ "modesetting" ];
    }
  '';
  machine = pkgs.writeText "machine.nix" ''{ user = "tool"; hostName = "laptop"; timeZone = "Europe/Madrid"; }'';
  # What a clone holds: the drivers and disks of the machine that runs this test are not those of the one in it.
  clone = pkgs.runCommand "clone" { } "cp -r ${../.} $out && chmod -R u+w $out && rm -rf $out/hosts/pc/{local,machine.nix,hardware-configuration.nix}";
  # Evaluated from the same files as in the machine, so that there is nothing left to build in there: it has no network.
  repo = pkgs.runCommand "repo" { } ''
    cp -r ${clone} $out && chmod -R u+w $out && cp ${hardware} $out/hosts/pc/hardware-configuration.nix
    cp ${machine} $out/hosts/pc/machine.nix
  '';
  target = ((import "${repo}/flake.nix").outputs {
    self = { };
    inherit nixpkgs zen-browser;
  }).nixosConfigurations.pc.config.system.build.toplevel;
  minimal = (nixpkgs.lib.nixosSystem {
    modules = [
      { nixpkgs.pkgs = pkgs; }
      ({ lib, ... }: {
        imports = [ "${nixpkgs}/nixos/modules/profiles/qemu-guest.nix" "${nixpkgs}/nixos/modules/testing/test-instrumentation.nix" ];
        boot.initrd.availableKernelModules = [ "virtio_pci" "virtio_blk" ];
        fileSystems."/" = { device = "/dev/disk/by-label/nixos"; fsType = "ext4"; };
        fileSystems."/boot" = { device = "/dev/disk/by-label/BOOT"; fsType = "vfat"; };
        boot.loader.systemd-boot.enable = true;
        boot.loader.timeout = 0;
        networking.hostName = "laptop";
        time.timeZone = "Europe/Madrid";
        users.users.tool = { isNormalUser = true; extraGroups = [ "wheel" ]; initialPassword = "birthday"; };
        security.sudo.wheelNeedsPassword = false;
        system.stateVersion = "27.05";
      })
    ];
  }).config.system.build.toplevel;
in
pkgs.testers.runNixOSTest {
  name = "lilith-install";
  nodes.machine = {
    virtualisation = {
      emptyDiskImages = [ 61440 ];
      additionalPaths = [ minimal target "${nixpkgs}" "${zen-browser}" ];
      useEFIBoot = true;
      memorySize = 3072;
      cores = 4;
    };
    environment.systemPackages = with pkgs; [ nixos-install-tools dosfstools parted ];
    nix.settings.experimental-features = [ "nix-command" ];
  };
  testScript = ''
    machine.wait_for_unit("multi-user.target")
    machine.succeed(
        "parted -s /dev/vdb mklabel gpt mkpart ESP fat32 1MiB 1025MiB set 1 esp on mkpart root ext4 1025MiB 100%",
        "udevadm settle", "mkfs.vfat -n BOOT /dev/vdb1", "mkfs.ext4 -q -L nixos /dev/vdb2",
        "mkdir -p /mnt && mount /dev/vdb2 /mnt && mkdir /mnt/boot && mount /dev/vdb1 /mnt/boot",
        "nixos-install --system ${minimal} --no-root-passwd --no-channel-copy",
        "nix copy --no-check-sigs --to /mnt ${target} ${nixpkgs} ${zen-browser}",
        "mkdir -p /mnt/etc/nixos && cp ${hardware} /mnt/etc/nixos/hardware-configuration.nix",
        "mkdir -p /mnt/home/tool && cp -r ${clone} /mnt/home/tool/clone && chmod -R u+w /mnt/home/tool/clone && chown -R 1000:100 /mnt/home/tool",
        "umount -R /mnt",
    )
    machine.shutdown()

    new = create_machine("${pkgs.qemu_kvm}/bin/qemu-kvm -m 5120 -smp 4 -machine accel=kvm:tcg -cpu max"
        + " -vga none -device virtio-gpu-pci,xres=1920,yres=1080"
        + " -drive if=pflash,format=raw,unit=0,readonly=on,file=${pkgs.OVMF.firmware}"
        + f" -drive file={machine.state_dir}/empty0.qcow2,if=virtio,format=qcow2,cache=unsafe"
        + " -device virtio-rng-pci", name="new")
    # The driver does not stop a machine that was made here, and the build would wait for it for ever.
    try:
        new.start()
        with subtest("install.sh on the minimal system"):
            new.wait_for_unit("multi-user.target", timeout=120)
            assert "not as root" in new.fail("/home/tool/clone/install.sh 2>&1")
            before = new.succeed("find /home/tool /boot | sort | sha256sum; readlink -f /nix/var/nix/profiles/system")
            print(new.succeed("su - tool -c '~/clone/install.sh --offline --dry-run' 2>&1"))
            assert before == new.succeed("find /home/tool /boot | sort | sha256sum; readlink -f /nix/var/nix/profiles/system")
            print(new.succeed("su - tool -c '~/clone/install.sh --offline --yes' 2>&1", timeout=600))
            new.succeed("[ $(readlink -f /nix/var/nix/profiles/system) = ${target} ]")
            # Again, from where it is now.
            new.succeed("su - tool -c '~/Projects/lilith-nixos/install.sh --offline --yes' 2>&1", timeout=600)
            password = new.succeed("grep ^tool: /etc/shadow | cut -d: -f2")
            new.shutdown()
        with subtest("the whole system starts"):
            new.start()
            new.wait_for_unit("display-manager.service", timeout=180)
            new.succeed("[ $(readlink -f /run/current-system) = ${target} ] && [ $(hostname) = laptop ] && date +%Z | grep -q CE")
            assert password == new.succeed("grep ^tool: /etc/shadow | cut -d: -f2")
            new.succeed("getent passwd tool | grep -q zsh && id -nG tool | grep -q networkmanager")
            new.succeed("[ $(stat -c %U:%G /home/tool/Projects/lilith-nixos/flake.nix) = tool:users ]")
            new.succeed("su - tool -c 'command -v lilith birthday-shell'")
            new.sleep(10)
            print(new.succeed("systemctl --failed --no-pager; ls /boot/loader/entries"))
            new.fail("systemctl --failed --no-legend | grep .")
            new.screenshot("login")
        with subtest("a generation that is gone leaves the boot menu"):
            new.succeed("nix-collect-garbage --delete-old", timeout=300)
            assert int(new.succeed("ls /boot/loader/entries | grep -c nixos")) > 1
            new.succeed("systemctl start nix-gc", timeout=300)
            entries = new.succeed("grep -h ^options /boot/loader/entries/nixos*")
            print(entries)
            assert entries.count("init=") == 1 and "${target}" in entries, entries
    finally:
        new.crash()
  '';
}
