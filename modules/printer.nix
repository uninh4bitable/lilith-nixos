# Canon G2110 (USB 04a9:183a) with Gutenprint. CUPS only runs while a USB printer is plugged in.
{ lib, pkgs, ... }:
let
  queue = "Canon_G2010_Gutenprint";
  # It repeats its status without end on the way back, which floods the channel: print in one direction.
  quirk = pkgs.writeTextDir "share/cups/usb/canon-g2010.usb-quirks" "0x04a9 0x183a unidir\n";
  withPrinter = { wantedBy = lib.mkForce [ "printer.target" ]; partOf = [ "printer.target" ]; };
in
{
  services.printing = {
    enable = true;
    startWhenNeeded = true;
    drivers = [ pkgs.gutenprint quirk ];
    browsing = false;
    # Either of the two, if set the other way, keeps cupsd from ending when it is idle.
    webInterface = false;
    extraConf = ''
      PreserveJobFiles No
      IdleExitTimeout 60
      ErrorPolicy retry-job
      MaxLogSize 1m
    '';
  };

  # udev pulls printer.target in while a USB printer is there (99-systemd.rules).
  systemd.sockets.cups = withPrinter;
  systemd.services.cups.partOf = [ "printer.target" ];

  # The queue, made the first time the printer is seen: its address holds the serial number, which
  # does not belong in this repository.
  systemd.services.birthday-printer = {
    description = "Sets up the queue of the Canon G2110";
    wantedBy = [ "printer.target" ];
    after = [ "cups.socket" ];
    requires = [ "cups.socket" ];
    path = [ pkgs.cups pkgs.gawk ];
    serviceConfig.Type = "oneshot";
    script = ''
      lpstat -p ${queue} > /dev/null 2>&1 && exit 0
      uri=$(lpinfo --include-schemes usb -v | awk '/Canon\/G2010/ { print $2; exit }')
      [ -n "$uri" ] || { echo "no Canon G2010 on USB"; exit 0; }
      lpadmin -p ${queue} -v "$uri" -m gutenprint.5.3://bjc-PIXMA-G2000/expert -E \
        -o printer-error-policy=retry-job -o printer-is-shared=false -o PageSize=Letter
      lpadmin -d ${queue}
    '';
  };
}
