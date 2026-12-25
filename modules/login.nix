# SDDM on Weston's kiosk shell, with the Birthday theme.
{ lib, pkgs, user, ... }:
{
  services.displayManager = {
    sessionPackages = [ pkgs.birthday-session ];
    defaultSession = "birthday";
    sddm = {
      enable = true;
      package = pkgs.kdePackages.sddm;
      theme = "birthday";
      wayland.enable = true;
      # Where there are two GPUs Weston may take NVIDIA's EGL and then lights no output: Mesa's only.
      wayland.compositorCommand = lib.concatStringsSep " " [
        "${pkgs.coreutils}/bin/env __EGL_VENDOR_LIBRARY_FILENAMES=/run/opengl-driver/share/glvnd/egl_vendor.d/50_mesa.json"
        "${lib.getExe pkgs.weston} --shell=kiosk"
      ];
      settings.Theme = { CursorTheme = "Birthday-Parasite"; CursorSize = 24; };
    };
  };
  environment.systemPackages = [ pkgs.birthday-greeter pkgs.birthday-cursor ];
  # Of the user, so the shell can refresh the login without root.
  systemd.tmpfiles.rules = [ "d /var/lib/birthday-greeter 0755 ${user} users -" ];
}
