# The interactive shell of this desktop, sourced by ~/.zshrc. What is not installed is left out.
has() { (( $+commands[$1] )) }

# -U: a folder that is there already is not added a second time.
typeset -gU path
path=(~/.local/bin(N/) ~/go/bin(N/) $path)
export XMODIFIERS=@im=fcitx # Wayland programs reach fcitx5 without it, X11 ones do not

# --- History and moving about ---
HISTFILE=~/.zhistory HISTSIZE=50000 SAVEHIST=10000
setopt append_history hist_ignore_all_dups
setopt auto_cd auto_pushd pushd_ignore_dups pushd_minus
setopt extended_glob no_case_glob numeric_glob_sort rc_expand_param
setopt no_beep no_check_jobs

# --- Completion ---
(( $+functions[compdef] )) || { autoload -Uz compinit && compinit }
zstyle ':completion:*' menu select
zstyle ':completion:*' completer _expand _complete _ignored _approximate
zstyle ':completion:*' matcher-list 'm:{[:lower:][:upper:]}={[:upper:][:lower:]}'
zstyle ':completion:*' list-colors ${(s.:.)LS_COLORS}
zstyle ':completion:*' rehash true
zstyle ':completion:*' use-cache on
zstyle ':completion:*' cache-path ${XDG_CACHE_HOME:-$HOME/.cache}/zcache
zstyle ':completion:*:descriptions' format '%F{red}%d%f'

# --- Keys ---
# The terminal says what its keys send, but only in application mode (smkx).
bindkey -e
if (( $+terminfo[smkx] && $+terminfo[rmkx] )); then
  autoload -Uz add-zle-hook-widget
  _keys_on() { echoti smkx }
  _keys_off() { echoti rmkx }
  add-zle-hook-widget line-init _keys_on
  add-zle-hook-widget line-finish _keys_off
fi
autoload -Uz up-line-or-beginning-search down-line-or-beginning-search
zle -N up-line-or-beginning-search
zle -N down-line-or-beginning-search
() {
  local key does
  for key does in \
    kcuu1 up-line-or-beginning-search kcud1 down-line-or-beginning-search \
    kpp up-line-or-history knp down-line-or-history \
    khome beginning-of-line kend end-of-line \
    kdch1 delete-char kcbt reverse-menu-complete \
    kLFT5 backward-word kRIT5 forward-word \
    kLFT3 backward-word kRIT3 forward-word
  do
    [[ -n $terminfo[$key] ]] && bindkey -- $terminfo[$key] $does
  done
}

# --- What others wrote ---
() {
  local name
  for name in zsh-autosuggestions zsh-history-substring-search zsh-syntax-highlighting; do
    [[ -r /usr/share/zsh/plugins/$name/$name.zsh ]] && source /usr/share/zsh/plugins/$name/$name.zsh
  done
}
has fzf && source <(fzf --zsh)
has starship && source <(starship init zsh)

# The window is called after the folder.
_title() { print -Pn '\e]0;%~\a' }
autoload -Uz add-zsh-hook && add-zsh-hook precmd _title

# --- Short names ---
if has eza; then
  () {
    local all='eza --color=always --icons --group-directories-first'
    alias ls="$all -al" la="$all -a" ll="$all -l" lt="$all -aT"
  }
fi
has bat && alias cat='bat --style=header'
if has ugrep; then
  alias grep='ugrep --color=auto' egrep='ugrep -E --color=auto' fgrep='ugrep -F --color=auto'
fi
alias ip='ip -color=auto'
alias ..='cd ..' ...='cd ../..' ....='cd ../../..'
# The system is this flake: `upd` moves it to today's packages, `cleanup` drops the generations before this one.
alias rebuild='nixos-rebuild switch --sudo --flake path:$HOME/Projects/lilith-nixos#victus'
alias upd='nix flake update --flake ~/Projects/lilith-nixos && rebuild'
alias cleanup='sudo nix-collect-garbage --delete-old'

# fastfetch beside the picture in its folder, in letters.
if has jp2a && has fastfetch; then
  fetch() {
    local -a art info
    local -i i
    art=("${(@f)$(jp2a --colors --width=45 ${XDG_CONFIG_HOME:-$HOME/.config}/fastfetch/fastfetch.png 2> /dev/null)}")
    (( $#art > 1 )) || { command fastfetch; return }
    info=("${(@f)$(command fastfetch --logo none --pipe false)}")
    for (( i = 1; i <= $#art || i <= $#info; i++ )); do
      print -r -- " $art[i]"$'\e[0m\e[50G'"$info[i]"
    done
  }
  alias fastfetch=fetch
fi

unfunction has
