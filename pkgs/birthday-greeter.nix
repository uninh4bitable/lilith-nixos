# The SDDM theme. The shell writes its live palette and picture into /var/lib/birthday-greeter.
{ runCommand, gallant-raster-term }:
runCommand "birthday-greeter" { } ''
  d=$out/share/sddm/themes/birthday
  mkdir -p $out/share/sddm/themes
  cp -r ${../src/greeter/birthday} $d
  chmod -R u+w $d
  install -Dm644 ${gallant-raster-term}/share/fonts/truetype/GallantRasterTerm.ttf $d/fonts/GallantRasterTerm.ttf
  ln -s /var/lib/birthday-greeter/theme.conf.user $d/theme.conf.user
''
