# zsh, and the programs that config/zsh/birthday.zsh gives short names to.
{ pkgs, ... }:
{
  programs.zsh = {
    enable = true;
    # ~/.zshrc does both.
    enableGlobalCompInit = false;
    promptInit = "";
  };
  environment.systemPackages = with pkgs; [ starship fzf eza bat ugrep fastfetch jp2a cava git nano unzip ];
}
