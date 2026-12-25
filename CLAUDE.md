# For the agent that installs this

The user has a minimal NixOS and wants the whole system of this repository on it. Do it with `install.sh`; do not
install programs one by one, and do not write a configuration of your own.

1. Clone to `~/Projects/lilith-nixos`, as the normal user, not as root.
2. `./install.sh --dry-run`. If it stops, it says what is missing. Solve that and run it again.
3. `./install.sh --yes`. It keeps the name and the time zone that the machine has. It downloads some 3 GB and compiles for
   a while, longer than a command may take in the foreground: run it in the background and wait for it to end.
4. When it says "Installed.", tell the user to restart. Do not restart by yourself.

- Never format, partition or delete anything. `install.sh` does not either.
- sudo without a password: `security.sudo.wheelNeedsPassword = false;` in `/etc/nixos/configuration.nix`, then the user
  runs `sudo nixos-rebuild switch` once. This system asks for the password again.
- A build that fails: the error names the package; `nix log` shows why. A download that broke off: run it again, what is
  done is kept.
- What the hardware needs beyond Mesa, an NVIDIA driver or a printer, goes into `hosts/pc/local/default.nix` before step 3.
- `hosts/pc/{hardware-configuration,machine}.nix` and `hosts/pc/local/` belong to the machine. They are not in git, so the
  flake is always named with `path:`, as in `sudo nixos-rebuild boot --flake path:$HOME/Projects/lilith-nixos#pc`.
- This repository is public: no model, serial number, address or name of a machine in a file that git tracks.

After the restart, in the new session, these say whether all is there:

```bash
systemctl --failed; systemctl --user --failed
lilithctl state | head -n1 | jq .realwall     # on, eye, spinning
```

What a virtual machine cannot show, and has to be tried on the machine: Wi-Fi, Bluetooth, sound, brightness, suspend, an
external display, and what `hosts/pc/local/` sets up.
