# fcitx5, started by startup.sh. Only the US layout is set up: without this file nothing else changes,
# and some 30 MB stay free.
{ pkgs, ... }:
{
  i18n.inputMethod = {
    enable = true;
    type = "fcitx5";
    fcitx5.waylandFrontend = true;
    fcitx5.addons = [ pkgs.fcitx5-gtk ];
  };
}
