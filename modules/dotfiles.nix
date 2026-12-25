# The files of the desktop in the home, linked to the store. What the shell or its owner changes is copied
# once and left alone. The same map as manifest.tsv of the Arch repository.
{ lib, pkgs, user, ... }:
let
  src = pkgs.birthday-config;
  link = to: from: "L+ %h/${to} - - - - ${src}/${from}";
  # With an owner: else the copy is to belong to root, as in the store, which a user may not give away.
  seed = to: from: "C %h/${to} 0644 ${user} users - ${src}/${from}";
in
{
  systemd.user.tmpfiles.users.${user}.rules = [
    "d %h/.config 0755 - - -"
    "d %h/.local/share/birthday/wallpapers 0755 - - -"
    (link ".config/birthday/shell" "config/birthday/shell")
    (seed ".config/birthday/settings.json" "config/birthday/settings.json")
    (seed ".config/birthday/display.json" "seed/display.json")
    (seed ".config/xfce4/xfconf/xfce-perchannel-xml/thunar.xml" "seed/thunar.xml")
    (link ".config/lilith/session.sh" "config/lilith/session.sh")
    (link ".config/lilith/startup.sh" "config/lilith/startup.sh")
    (link ".config/ghostty/config.ghostty" "config/ghostty/config.ghostty")
    (link ".config/ghostty/flesh.glsl" "config/ghostty/flesh.glsl")
    (link ".config/ghostty/guts.glsl" "config/ghostty/guts.glsl")
    (seed ".config/ghostty/colors.ghostty" "config/ghostty/colors.ghostty")
    (link ".config/cava/config" "config/cava/config")
    (link ".config/cava/config_base" "config/cava/config_base")
    (link ".config/cava/shaders" "config/cava/shaders")
    (link ".config/fastfetch/config.jsonc" "config/fastfetch/config.jsonc")
    (link ".config/gtk-3.0/settings.ini" "config/gtk-3.0/settings.ini")
    (link ".config/gtk-4.0/settings.ini" "config/gtk-4.0/settings.ini")
    (link ".config/qt6ct/qt6ct.conf" "config/qt6ct/qt6ct.conf")
    (link ".config/gamemode.ini" "config/gamemode.ini")
    (link ".config/starship.toml" "config/starship.toml")
    (link ".config/zsh/birthday.zsh" "config/zsh/birthday.zsh")
    (link ".zshrc" "home/.zshrc")
  ];
}
