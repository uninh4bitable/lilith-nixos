# The programs of the desktop. Super+X, B, N and Z start the first four.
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
    pkgs.sone
    pkgs.discord
    pkgs.nuvio
    pkgs.ffmpegthumbnailer
    pkgs.file-roller
  ];

  programs.thunar = {
    enable = true;
    plugins = with pkgs; [ thunar-volman thunar-archive-plugin thunar-media-tags-plugin ];
  };
  programs.xfconf.enable = true;
  services.gvfs.enable = true;
  services.tumbler.enable = true;

  xdg.mime.defaultApplications =
    lib.genAttrs [ "x-scheme-handler/http" "x-scheme-handler/https" "x-scheme-handler/chrome" "text/html" "application/xhtml+xml" ] (_: zenDesktop)
    // { "inode/directory" = "thunar.desktop"; };
}
