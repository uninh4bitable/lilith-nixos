# Third-party notices

## CAVA "Orion" shaders — MIT
`config/cava/shaders/orion_*.frag`, © 2026 rezky_nightky (SPDX header kept in each file).

## Lilith compositor — GPL-3.0-or-later
`compositor/lilith/` holds patches against, and configuration headers derived from, Lilith
(https://github.com/ohto121/lilith, commit pinned in `upstream.env`), © 2026 wh1tepearl, umix11.
Lilith derives from dwl, dwm, sway and tinywl, whose notices ship as `LICENSE.dwl`, `LICENSE.dwm`,
`LICENSE.sway` and `LICENSE.tinywl` in its source tree. The patches and headers are distributed
under the same GPL-3.0-or-later. `scripts/lilith/build.sh` builds the compositor from the pinned
upstream source; no Lilith binary is committed.

## Lilith rice by ceapeapea — no license stated
https://github.com/ceapeapea/lilith-dotfiles (commit pinned in `upstream.env`) carries no license
file, so no file of its own is copied. The configuration headers under `compositor/lilith/config/`
are Lilith's (GPL, above; `config_animation.h` is unchanged upstream), with values chosen to match
the rice's look: its colour roles, borders and spawn-region style, and Gallant Raster Term at 13 pt
in the terminal. Credit to ceapeapea for the look this session follows.

## PAM rules — Arch Linux pambase
The rules of `config/birthday/shell/pam/unlock` are those of `auth` and `account` in Arch's `/etc/pam.d/system-auth`,
without three of them (the file says which and why).

## wlroots 0.19 — MIT; fcft — MIT
Built from pinned upstream tags into `~/.local/opt/lilith` by `scripts/lilith/build.sh`;
not redistributed here, apart from the small wlroots patches in `compositor/wlroots/patches`. wlroots © 2017–2023 Drew DeVault, Jari Vetoniemi and contributors;
fcft © 2019 Daniel Eklöf.

## Gallant Raster Term — BSD-2-Clause
Installed by `scripts/lilith/build.sh fonts` from https://github.com/NanoBillion/gallant (commit
pinned in `upstream.env`) together with its `LICENSE`, © 2025 Jens Schweikhardt; derived from the
Sun Gallant console font distributed with FreeBSD. The font itself is not redistributed here. `config/discord/BirthdayWords.ttf` is a modified
copy of it (other metrics and name, made by `scripts/discord/words_font.py`), under the same licence:

```text
BSD 2-Clause License

Copyright (c) 2025, Jens Schweikhardt

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this
   list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright notice,
   this list of conditions and the following disclaimer in the documentation
   and/or other materials provided with the distribution.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```
`scripts/greeter/greeter.sh install` copies the installed font and its `LICENSE` into the SDDM
theme on the same machine (`/usr/share/sddm/themes/birthday/fonts/`).

## wlr-gamma-control-unstable-v1 protocol — MIT-style (X11)
`native/birthday-display/protocols/wlr-gamma-control-unstable-v1.xml`, © 2015 Giulio Camuffo,
© 2018 Simon Ser; the permission notice is kept inside the file.

## Wayland protocol definitions for the test clients — MIT-style (X11)
`tests/lilith/clients/*/protocols/*.xml`: xdg-shell, presentation-time, pointer-constraints,
relative-pointer and tearing-control from wayland-protocols, virtual-keyboard-unstable-v1, and
wlr-virtual-pointer-unstable-v1 (© 2019 Josef Gajdusek). Each file keeps its copyright and
permission notice.

## Not included (user-supplied)
- Wallpapers: no redistribution license; put your own in `~/.local/share/birthday/wallpapers/`.
- Fonts (M PLUS 2, JetBrains Mono Nerd, Noto Emoji) are installed from Arch/AUR packages under their own licenses.
