# The programs of the desktop. Super+X, B and N start the terminal, the browser and Thunar.
{ lib, pkgs, zen-browser, ... }:
let
  zen = zen-browser.packages.${pkgs.stdenv.hostPlatform.system}.beta;
  zenDesktop = "zen-beta.desktop";
in
{
  environment.systemPackages = [
    pkgs.ghostty
    zen
    # The name that the key and the launcher know.
    (pkgs.runCommand "zen-browser" { } "mkdir -p $out/bin && ln -s ${lib.getExe zen} $out/bin/zen-browser")
    pkgs.discord
    pkgs.discord-phoenix
    pkgs.nuvio
    pkgs.ffmpegthumbnailer
    pkgs.file-roller
    # Opens the recordings. mpvpaper brings it along anyway, but not to where xdg-open looks.
    pkgs.mpv
    # Programs that register what they open call its update-desktop-database.
    pkgs.desktop-file-utils
  ];

  programs.thunar = {
    enable = true;
    plugins = with pkgs; [ thunar-volman thunar-archive-plugin thunar-media-tags-plugin ];
  };
  programs.xfconf.enable = true;
  services.gvfs.enable = true;
  services.tumbler.enable = true;

  xdg.mime.defaultApplications =
    lib.genAttrs [ "x-scheme-handler/http" "x-scheme-handler/https" "x-scheme-handler/chrome" "text/html" "application/xhtml+xml" "application/pdf" ] (_: zenDesktop)
    // { "inode/directory" = "thunar.desktop"; "x-scheme-handler/discord" = "com.discord.libdiscord.desktop"; };
}
