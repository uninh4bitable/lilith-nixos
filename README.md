# lilith-nixos

The Lilith compositor and the Birthday shell as a complete NixOS system, and nothing that they do not need.

| | |
|---|---|
| `src/` | the source: Lilith's and wlroots' patches, the Rust programs, the config files, the login theme |
| `pkgs/` | what nixpkgs does not have: Lilith, Birthday, Nuvio, Discord Phoenix, Gallant, the cursor, the login theme |
| `modules/` | the system: `base` · `desktop` · `dotfiles` · `login` · `apps` · `shell` · `input-method` · `keyring` |
| `hosts/pc/` | the machine: boot loader, and what is not in git, its disks, name, drivers and devices |
| `tests/` | virtual machines that boot the desktop and run the installer |

## Install

First a minimal NixOS from its ISO, through UEFI, with an EFI partition of 512 MB or more at `/boot`. In its
`configuration.nix`, a user in the group `wheel`, and the Wi-Fi, which is off unless it is asked for:

```nix
networking.networkmanager.enable = true;
users.users.tool = { isNormalUser = true; extraGroups = [ "wheel" "networkmanager" ]; };
```

Give that user a password before the restart: `nixos-enter --root /mnt -c 'passwd tool'`. Then, on the installed system,
as that user (`nmtui` connects the Wi-Fi):

```bash
nix-shell -p git --run 'git clone --depth 1 https://github.com/uninh4bitable/lilith-nixos.git ~/Projects/lilith-nixos'
cd ~/Projects/lilith-nixos
./install.sh
```

It checks the machine, asks for its name and time zone, builds the whole system, makes it the default of the boot menu
and tells you to restart. It formats nothing, and the minimal system stays in the menu. To see it first:
`./install.sh --dry-run`.

### With Claude Code

It cannot type a password, so the minimal `configuration.nix` also gets the line below. This system replaces that file,
and asks for the password again.

```nix
security.sudo.wheelNeedsPassword = false;
```

```bash
NIXPKGS_ALLOW_UNFREE=1 nix-shell -p claude-code git --run claude
```

Then give it the address of this repository. `CLAUDE.md` tells it the rest.

On NixOS a script installs no packages one by one: this repository says what the system is, and `nixos-rebuild` makes it so.

### Drivers and devices

What only one machine has goes into `hosts/pc/local/default.nix`, a NixOS module that git ignores: the driver of an NVIDIA
card, a printer, rules for a keyboard. Without it the graphics are Mesa's. Keep a copy of that folder, it is nowhere else.

## Every day

| | |
|---|---|
| `rebuild` | apply this repository |
| `upd` | newest packages, then apply |
| `cleanup` | drop old generations |

A generation that does not work: pick the one before it in the boot menu.

A key: `src/compositor/lilith/config/config_keys.h`. A program: `modules/apps.nix`. Colours and settings are changed
in the shell itself; those files are only seeded.

## Check

```bash
nix build -L .#checks.x86_64-linux.desktop    # login, keys, panels, lock screen; pictures in result/
nix build -L .#checks.x86_64-linux.panels     # Real Wall, and what every key opens
nix build -L .#checks.x86_64-linux.mechanics  # groups, tethers, the black hole, wormholes, undo, canvas
nix build -L .#checks.x86_64-linux.apps       # Zen, Nuvio, SONE, Discord, Phoenix
nix build -L .#checks.x86_64-linux.keyring    # a secret is kept, and nothing runs before one is asked for
nix build -L .#checks.x86_64-linux.install    # install.sh on a minimal NixOS, up to the login screen
```

Sources and licences: `src/THIRD_PARTY_NOTICES.md`.
