# The Birthday Parasite cursor in the default palette, for the login screen; the session makes its own.
{ runCommand, birthday }:
runCommand "birthday-cursor" { } ''
  mkdir -p icons $out/share/icons
  ${birthday}/bin/birthday-parasite render "$PWD/icons" ${../src/seed/app-theme.json} loop
  cp -rL icons/Birthday-Parasite $out/share/icons/Birthday-Parasite
''
