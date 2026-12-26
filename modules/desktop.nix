# Lilith and Birthday: the programs, their services and everything that their keys and scripts call
# (packages/packages.tsv of the Arch repository, checked against the source).
{ lib, pkgs, ... }:
let
  bin = name: "${pkgs.birthday}/bin/${name}";
  # The session hands its environment to the user manager (startup.sh): a PATH of NixOS in the unit
  # would hide it, and with it every program that the shell starts.
  unit = attrs: attrs // {
    enableDefaultPath = false;
    partOf = [ "graphical-session.target" ];
    after = [ "graphical-session.target" ];
  };
in
{
  hardware.graphics.enable = true;
  programs.xwayland.enable = true;
  programs.dconf.enable = true;
  # What programs ask the portal for. The shell sets the rest of the look.
  programs.dconf.profiles.user.databases = [
    { settings."org/gnome/desktop/interface".color-scheme = "prefer-dark"; }
  ];

  environment.systemPackages = with pkgs; [
    lilith birthday
    # wallpaper and palette
    mpvpaper matugen imagemagick ffmpeg socat
    # clipboard, screenshots, notifications, media
    wl-clipboard cliphist grim slurp imv libnotify playerctl brightnessctl pavucontrol pulseaudio
    # what the scripts are written in, and call
    python3 jq curl glib gsettings-desktop-schemas xdg-utils xdg-user-dirs procps util-linux
    # looks of GTK and Qt programs
    adwaita-icon-theme hicolor-icon-theme gnome-themes-extra qt6Packages.qt6ct
    hyprpolkitagent
  ];
  # The recorder needs a capability to capture the screen without asking.
  programs.gpu-screen-recorder.enable = true;
  programs.gamemode.enable = true;
  # The GPU serves the compositor before all programs, or it misses frames when they are busy. Lilith gives the
  # capability back as soon as it has its renderer.
  security.wrappers.lilith = {
    owner = "root";
    group = "root";
    capabilities = "cap_sys_nice+ep";
    source = "${pkgs.lilith}/bin/lilith";
  };

  # Puts QT_PLUGIN_PATH in the environment, where Qt looks for qt6ct.
  qt.enable = true;

  fonts = {
    enableDefaultPackages = false;
    packages = with pkgs; [ gallant-raster-term dejavu_fonts adwaita-fonts noto-fonts-color-emoji noto-fonts-cjk-sans ];
    fontconfig.defaultFonts = {
      sansSerif = [ "DejaVu Sans" ];
      serif = [ "DejaVu Serif" ];
      monospace = [ "DejaVu Sans Mono" ];
      emoji = [ "Noto Color Emoji" ];
    };
  };

  xdg.portal = {
    enable = true;
    wlr.enable = true;
    extraPortals = [ pkgs.xdg-desktop-portal-gtk ];
    config.lilith = {
      default = [ "gtk" ];
      "org.freedesktop.impl.portal.Screenshot" = [ "wlr" ];
      "org.freedesktop.impl.portal.ScreenCast" = [ "wlr" ];
      "org.freedesktop.impl.portal.Inhibit" = [ "none" ];
    };
  };

  systemd.packages = [ pkgs.hyprpolkitagent ];

  systemd.user.targets.birthday-session = {
    description = "Birthday session";
    bindsTo = [ "graphical-session.target" ];
    wants = [ "graphical-session-pre.target" ];
    after = [ "graphical-session-pre.target" ];
    before = [ "graphical-session.target" ];
  };
  systemd.user.services = {
    birthday = unit {
      description = "Birthday, the desktop shell";
      wantedBy = [ "graphical-session.target" ];
      serviceConfig = { Type = "exec"; ExecStart = bin "birthday-shell"; Restart = "on-failure"; RestartSec = 1; };
    };
    birthday-idle = unit {
      description = "Birthday Wayland idle timers and pre-sleep session lock"; # started by startup.sh
      unitConfig.ConditionEnvironment = "WAYLAND_DISPLAY";
      serviceConfig = { Type = "exec"; ExecStart = bin "birthday-idle"; Restart = "on-failure"; RestartSec = 2; };
    };
    birthday-display = unit {
      description = "Birthday Display Engine (Night Light and colour profiles)";
      wantedBy = [ "graphical-session.target" ];
      unitConfig = { ConditionEnvironment = "WAYLAND_DISPLAY"; StartLimitIntervalSec = 60; StartLimitBurst = 6; };
      serviceConfig = {
        Type = "exec";
        ExecStart = "${bin "birthday-display"} daemon";
        Restart = "on-failure";
        RestartSec = 2;
        NoNewPrivileges = true;
        LockPersonality = true;
        RestrictRealtime = true;
        MemoryDenyWriteExecute = true;
        SystemCallArchitectures = "native";
      };
    };
    birthday-reminders = {
      description = "Says which events are due";
      enableDefaultPath = false;
      # Else the journal says twice a minute that it ran.
      serviceConfig = { Type = "oneshot"; ExecStart = "${bin "birthdayctl"} calendar notify"; LogLevelMax = "notice"; };
    };
  };
  systemd.user.timers.birthday-reminders = {
    description = "Looks once a minute whether an event is due";
    wantedBy = [ "timers.target" ];
    timerConfig = { OnCalendar = "minutely"; Persistent = true; };
  };
}
