#!/usr/bin/env bash
#
# Updates Klue Server to its newest version and starts it the way it was started before.
# Everything is read from the server's container, so a changed port or KLUE_PORT, the data
# in a folder rather than a volume, another KLUE_DATA, extra networks, limits and labels
# all carry over. The data is backed up first, and if the new version doesn't come up with
# the same key, the old one is put back as it was.
#
#   curl -fsSL https://raw.githubusercontent.com/karimawi/Klue/main/crates/klue-server/update.sh | sudo bash
#
# Options go after `bash -s --`, as in `… | sudo bash -s -- --dry-run`; --help lists them.
# docs/server.md#updating says more, and how to update by hand.
#
# The docker inspect templates are in single quotes on purpose:
# shellcheck disable=SC2016

set -o pipefail

OFFICIAL=ghcr.io/karimawi/klue-server
DOCS=https://github.com/karimawi/Klue/blob/main/docs/server.md#updating
DOCKER=${DOCKER:-docker}
# Separates the fields docker inspect prints. The templates below write it as ^.
US=$'\037'

usage() {
  cat <<'EOF'
Updates Klue Server to its newest version, keeping its data and the way it was started.

  --name NAME       the server's container, when there's more than one
  --version X.Y.Z   that version instead of the newest
  --image IMAGE     another image: a mirror, or one built on this machine
  --no-pull         use the image already on this machine
  --backup-dir DIR  where the data's backup goes (~/klue-backups)
  --keep-old-image  leave the old version's image on this machine
  --no-compose      replace the container itself, even if Docker Compose made it
  --force           replace the container even when it's up to date, or when
                    some of its options can't be carried over
  --dry-run         show what would be done, and change nothing
  -y, --yes         go ahead without asking
  -h, --help        this

DOCKER=/path/to/docker picks another docker command.
EOF
}

if [ -t 1 ] && [ -z "${NO_COLOR:-}" ]; then
  bold=$'\033[1m' dim=$'\033[2m' red=$'\033[31m' green=$'\033[32m' yellow=$'\033[33m' plain=$'\033[0m'
else
  bold='' dim='' red='' green='' yellow='' plain=''
fi

say() { printf '%s\n' "$*"; }
ok() { printf '%s✓%s %s\n' "$green" "$plain" "$*"; }
note() { printf '%s!%s %s\n' "$yellow" "$plain" "$*"; }
row() { printf '  %s%-9s%s %s\n' "$dim" "$1" "$plain" "$2"; }
die() {
  printf '%s✗%s %s\n' "$red" "$plain" "$*" >&2
  exit 1
}

# ask QUESTION [n]: yes unless the answer is no, or with n, no unless it's yes.
ask() {
  local answer hint='[Y/n]'
  [ "$2" = n ] && hint='[y/N]'
  [ "$yes" = 1 ] && return 0
  (exec </dev/tty) 2>/dev/null || die "There's no terminal to ask on. Run it again with --yes to go ahead without asking."
  printf '%s %s ' "$1" "$hint"
  read -r answer </dev/tty || answer=
  case $answer in
    [Yy]*) return 0 ;;
    [Nn]*) return 1 ;;
    *) [ "$2" != n ] ;;
  esac
}

dk() { "$DOCKER" "$@"; }
cins() { dk container inspect --format "${2//^/$US}" "$1" 2>/dev/null; }
iins() { dk image inspect --format "${2//^/$US}" "$1" 2>/dev/null; }
exists() { dk container inspect --format '{{.Id}}' "$1" >/dev/null 2>&1; }
lines() { grep -v '^$'; }
last_line() { lines <"$1" | tail -n 1; }
listed() { tr '\n' ' ' | sed 's/ *$//; s/ /, /g'; }
plain_text() { tr -d '\033' | sed 's/\[[0-9;]*m//g'; }
# What a container printed, without the box the key is shown in.
logs_of() { dk logs --tail "$2" "$1" 2>&1 | plain_text | grep -v -e '^┌' -e '^│' -e '^└' -e 'klue://' | sed 's/^/    /'; }

is_version() {
  case $1 in
    '' | *[!0-9.]* | .* | *. | *..*) return 1 ;;
    *.*) return 0 ;;
    *) return 1 ;;
  esac
}

# older A B: whether version A comes before version B.
older() {
  local a=$1 b=$2 x y
  while [ -n "$a$b" ]; do
    x=${a%%.*} y=${b%%.*}
    [ "${x:-0}" -lt "${y:-0}" ] && return 0
    [ "${x:-0}" -gt "${y:-0}" ] && return 1
    case $a in *.*) a=${a#*.} ;; *) a= ;; esac
    case $b in *.*) b=${b#*.} ;; *) b= ;; esac
  done
  return 1
}

# Splits an image reference into ref_repo, ref_tag and ref_digest.
split_ref() {
  local r=$1
  ref_tag='' ref_digest=''
  case $r in *@*) ref_digest=${r#*@} r=${r%%@*} ;; esac
  case ${r##*/} in *:*) ref_tag=${r##*:} r=${r%:*} ;; esac
  ref_repo=$r
}

lower() { printf '%s' "$1" | tr '[:upper:]' '[:lower:]'; }

# The version an image's label gives, or failing that, the one its klue-server prints.
image_version() {
  local v
  v=$(iins "$1" '{{index .Config.Labels "org.opencontainers.image.version"}}')
  is_version "$v" || v=$(dk run --rm --network none --entrypoint klue-server "$1" version 2>/dev/null | head -n 1)
  is_version "$v" && printf '%s' "$v"
}

# The server's version: its image's label, its own answer, or the first line of its log.
server_version() {
  local v
  v=$(iins "$old_id" '{{index .Config.Labels "org.opencontainers.image.version"}}')
  if ! is_version "$v" && [ "$status" = running ]; then
    v=$(dk exec "$cid" klue-server version 2>/dev/null | head -n 1)
  fi
  if ! is_version "$v"; then
    v=$(dk logs "$cid" 2>&1 | grep 'Klue Server starting' | plain_text | sed -n 's/.*version="\{0,1\}\([0-9][0-9.]*\).*/\1/p' | tail -n 1)
  fi
  is_version "$v" && printf '%s' "$v"
}

# The top-level members of the JSON object on stdin, one a line: name^value, with
# null, false, 0 and empty things all as nothing.
members() {
  awk -v US="$US" '
    BEGIN { RS = "\001" }
    {
      s = $0; n = length(s); depth = 0; q = 0; esc = 0; start = 0
      for (i = 1; i <= n; i++) {
        c = substr(s, i, 1)
        if (q) {
          if (esc) esc = 0
          else if (c == "\\") esc = 1
          else if (c == "\"") q = 0
          continue
        }
        if (c == "\"") { q = 1; continue }
        if (c == "{" || c == "[") { if (++depth == 1) start = i + 1; continue }
        if (c == "}" || c == "]") { if (depth-- == 1) member(substr(s, start, i - start)); continue }
        if (c == "," && depth == 1) { member(substr(s, start, i - start)); start = i + 1 }
      }
    }
    function member(m,    p, k, v) {
      p = index(m, ":")
      if (p == 0) return
      k = substr(m, 1, p - 1); v = substr(m, p + 1)
      gsub(/"/, "", k)
      if (v == "null" || v == "[]" || v == "{}" || v == "\"\"" || v == "0" || v == "false" || v == "[0,0]") v = ""
      printf "%s%s%s\n", k, US, v
    }'
}

parse_args() {
  name='' version='' image='' pull=1 backup_dir='' keep_image=0 use_compose=1 force=0 dry=0 yes=0
  while [ $# -gt 0 ]; do
    case $1 in
      --name | --version | --image | --backup-dir)
        if [ $# -lt 2 ] || [ -z "$2" ]; then die "$1 needs a value."; fi
        case $1 in
          --name) name=$2 ;;
          --version) version=${2#v} ;;
          --image) image=$2 ;;
          --backup-dir) backup_dir=$2 ;;
        esac
        shift ;;
      --name=*) name=${1#*=} ;;
      --version=*) version=${1#*=} version=${version#v} ;;
      --image=*) image=${1#*=} ;;
      --backup-dir=*) backup_dir=${1#*=} ;;
      --no-pull) pull=0 ;;
      --keep-old-image) keep_image=1 ;;
      --no-compose) use_compose=0 ;;
      --force) force=1 ;;
      --dry-run) dry=1 ;;
      -y | --yes) yes=1 ;;
      -h | --help) usage; exit 0 ;;
      *) die "There's no option $1; --help lists them." ;;
    esac
    shift
  done
  [ -z "$version" ] || is_version "$version" || die "--version takes a version number, like 0.7.0."
  [ -z "$version" ] || [ -z "$image" ] || die "--version and --image don't go together: put the version in the image's tag."
}

check_docker() {
  local out
  command -v "$DOCKER" >/dev/null 2>&1 || die "There's no docker command here. Klue Server runs in Docker: is this the machine it's on?"
  if ! out=$(dk version --format '{{.Server.Version}}' 2>&1); then
    case $out in
      *[Pp]ermission\ denied*) die "Docker needs root here: run this again with sudo." ;;
      *) die "Docker isn't answering: $(printf '%s\n' "$out" | lines | tail -n 1)" ;;
    esac
  fi
  case $(dk version 2>/dev/null) in
    *[Pp]odman*) note "This docker is Podman. The updater is made for Docker, and may misread how the server was started." ;;
  esac
}

# Finds the server's container: the one --name gives, or the one running Klue Server.
find_server() {
  local rows n img cmd state count=0 running=0 pick='' pick_running='' list='' choice
  if [ -n "$name" ]; then
    server=$(cins "$name" '{{.Name}}') || die "There's no container called $name; docker ps -a lists them."
    server=${server#/}
    return
  fi
  rows=$(dk ps -a --no-trunc --format "{{.Names}}$US{{.Image}}$US{{.Command}}$US{{.State}}")
  while IFS=$US read -r n img cmd state; do
    n=${n%%,*}
    case "$img $cmd" in *klue-server*) ;; *) continue ;; esac
    case $n in '' | *-before-update | *-updating) continue ;; esac
    count=$((count + 1)) pick=$n list="$list$n$US$state"$'\n'
    [ "$state" = running ] && running=$((running + 1)) pick_running=$n
  done <<EOF
$rows
EOF
  if [ $count = 0 ]; then
    n=$(dk ps -a --format '{{.Names}}' | grep -e '-before-update$' | head -n 1)
    [ -z "$n" ] || die "There's no Klue Server here, but there's $n, left stopped by an update that didn't finish. To bring it back: docker rename $n ${n%-before-update} && docker start ${n%-before-update}"
    die "Couldn't find Klue Server's container. If its image has another name, say which container it is with --name."
  elif [ $count = 1 ]; then
    server=$pick
  elif [ $running = 1 ]; then
    server=$pick_running
  else
    [ "$yes" = 1 ] && die "There's more than one Klue Server here; say which with --name."
    (exec </dev/tty) 2>/dev/null || die "There's more than one Klue Server here; say which with --name."
    say "There's more than one Klue Server here:"
    printf '%s' "$list" | awk -F"$US" '{ printf "  %d. %s (%s)\n", NR, $1, $2 }'
    printf 'Which one? [1-%d] ' "$count"
    read -r choice </dev/tty || choice=
    case $choice in '' | *[!0-9]*) die "Nothing changed." ;; esac
    server=$(printf '%s' "$list" | awk -F"$US" -v n="$choice" 'NR == n { print $1 }')
    [ -n "$server" ] || die "Nothing changed."
  fi
}

check_leftovers() {
  local old=$server-before-update new=$server-updating
  if exists "$new"; then
    [ "$(cins "$new" '{{.State.Status}}')" = created ] || die "There's a container called $new from an earlier update. Look at it, remove it (docker rm -f $new), and run this again."
    # Made by an earlier run that stopped before using it.
    dk rm "$new" >/dev/null || die "Couldn't remove $new, left by an earlier update."
  fi
  if exists "$old"; then
    die "There's $old, the old server from an update that didn't finish. If $server works, remove it (docker rm $old) and run this again. To go back to it instead: docker rm -f $server && docker rename $old $server && docker start $server"
  fi
}

# Reads what the update needs to know about the server.
read_server() {
  local type vname source dest best='' workdir v
  cid=$(cins "$server" '{{.Id}}')
  short_id=${cid:0:12}
  ref=$(cins "$cid" '{{.Config.Image}}')
  old_id=$(cins "$cid" '{{.Image}}')
  status=$(cins "$cid" '{{.State.Status}}')
  project=$(cins "$cid" '{{index .Config.Labels "com.docker.compose.project"}}')
  service=$(cins "$cid" '{{index .Config.Labels "com.docker.compose.service"}}')
  compose_dir=$(cins "$cid" '{{index .Config.Labels "com.docker.compose.project.working_dir"}}')
  compose_files=$(cins "$cid" '{{index .Config.Labels "com.docker.compose.project.config_files"}}')
  compose_env=$(cins "$cid" '{{index .Config.Labels "com.docker.compose.project.environment_file"}}')
  swarm=$(cins "$cid" '{{index .Config.Labels "com.docker.swarm.service.name"}}')
  autoremove=$(cins "$cid" '{{.HostConfig.AutoRemove}}')

  cins "$cid" '{{range .Config.Env}}{{println .}}{{end}}' | lines >"$tmp/env.all"
  iins "$old_id" '{{range .Config.Env}}{{println .}}{{end}}' | lines >"$tmp/env.image"
  # The ones set for this container, not the image's own.
  grep -vxF -f "$tmp/env.image" "$tmp/env.all" >"$tmp/env"
  data_dir=$(sed -n 's/^KLUE_DATA=//p' "$tmp/env.all" | tail -n 1)
  port=$(sed -n 's/^KLUE_PORT=//p' "$tmp/env.all" | tail -n 1)
  data_dir=${data_dir:-/data} port=${port:-8443}
  case $data_dir in
    /*) ;;
    *) workdir=$(cins "$cid" '{{.Config.WorkingDir}}') data_dir=${workdir:-/}/$data_dir ;;
  esac
  while [ "$data_dir" != / ] && [ "${data_dir%/}" != "$data_dir" ]; do data_dir=${data_dir%/}; done
  data_base=${data_dir##*/} data_parent=${data_dir%/*}
  data_parent=${data_parent:-/}

  # Where the data is: the mount that holds KLUE_DATA, or the container itself.
  cins "$cid" '{{range .Mounts}}{{.Type}}^{{.Name}}^{{.Source}}^{{.Destination}}^{{.RW}}^{{.Propagation}}{{println}}{{end}}' | lines >"$tmp/mounts"
  data_kind=layer data_name='' data_source=''
  while IFS=$US read -r type vname source dest _ _; do
    case "$data_dir/" in "${dest%/}"/*) ;; *) continue ;; esac
    if [ ${#dest} -gt ${#best} ]; then
      best=$dest data_kind=$type data_name=$vname data_source=$source
    fi
  done <"$tmp/mounts"

  net_mode=$(cins "$cid" '{{.HostConfig.NetworkMode}}')
  networks=()
  while read -r v; do
    [ "$v" = "$net_mode" ] && continue
    [ "$v" = bridge ] && case $net_mode in '' | default | bridge) continue ;; esac
    networks+=("$v")
  done < <(cins "$cid" '{{range $n, $e := .NetworkSettings.Networks}}{{println $n}}{{end}}' | lines)

  v=$(cins "$cid" '{{.HostConfig.RestartPolicy.Name}}^{{.HostConfig.RestartPolicy.MaximumRetryCount}}')
  restart=${v%%"$US"*} restart_spec=${v%%"$US"*}
  case $restart in
    always | unless-stopped) ;;
    on-failure) [ "${v#*"$US"}" -gt 0 ] 2>/dev/null && restart_spec=on-failure:${v#*"$US"} ;;
    *) restart=no restart_spec=no ;;
  esac
  old_version=$(server_version)
}

# Downloads an image unless --no-pull says not to; on a terminal, Docker shows how far along.
fetch() {
  [ "$pull" = 1 ] || return 0
  say "Getting $1…"
  if [ -t 1 ]; then
    dk pull "$1" 2>"$tmp/pull.err" && return 0
  else
    dk pull -q "$1" >/dev/null 2>"$tmp/pull.err" && return 0
  fi
  return 1
}

# Picks the image to update to, gets it, and sets target, target_id and target_version.
pick_target() {
  local newest pinned=0 digest=0 built_here=0 v
  split_ref "$ref"
  if [ -n "$image" ]; then
    target=$image
  else
    # Another image is only downloaded from a registry its name gives, a mirror. A name
    # without one is on Docker Hub if the release workflow made the image, which it labels;
    # otherwise it was built here, and on Docker Hub it could be someone else's.
    case $(lower "$ref_repo") in
      "$OFFICIAL") ;;
      */*)
        case ${ref_repo%%/*} in
          *.* | *:* | localhost) ;;
          *) [ "$(iins "$old_id" '{{index .Config.Labels "io.github.karimawi.klue.published"}}')" = true ] || built_here=1 ;;
        esac
        ;;
      *) built_here=1 ;;
    esac
    if [ "$built_here" = 1 ] && [ "$pull" = 1 ]; then
      die "$server runs $ref, which was built on this machine. Build the new version the same way and run this with --no-pull, or move to the published image with --image $OFFICIAL."
    fi
    if [ -n "$version" ]; then
      target=$ref_repo:$version
    elif is_version "${ref_tag#v}"; then
      # Pinned to a version: it moves to the newest one, pinned the same way.
      target=$ref_repo:latest pinned=1
    else
      target=$ref_repo:${ref_tag:-latest}
      [ -n "$ref_digest" ] && digest=1
    fi
  fi
  fetch "$target" || die "Couldn't get $target: $(last_line "$tmp/pull.err")"
  target_id=$(iins "$target" '{{.Id}}') || die "There's no image $target on this machine."
  target_version=$(image_version "$target_id")
  if [ $pinned = 1 ]; then
    if [ -n "$target_version" ]; then
      newest=$target target=$ref_repo:$target_version
      [ "${ref_tag#v}" = "$ref_tag" ] || target=$ref_repo:v$target_version
      if [ "$pull" = 1 ] && ! dk pull -q "$target" >/dev/null 2>&1; then
        target=$newest
      fi
      if ! target_id=$(iins "$target" '{{.Id}}'); then
        target=$newest target_id=$(iins "$newest" '{{.Id}}')
      fi
    else
      note "$server is pinned to $ref_tag, and the newest image doesn't say its version, so the new container follows latest."
    fi
  fi
  if [ $digest = 1 ]; then
    # Pinned by digest: the new one is too.
    v=$(iins "$target_id" '{{range .RepoDigests}}{{println .}}{{end}}' | grep -F "$ref_repo@" | head -n 1)
    [ -n "$v" ] && target=$v
  fi
}

# The options the new container is made with, taken from the old one's: args for
# `docker create`, and command for after the image.
build_args() {
  local p ip hp spec t src dst ro prop covered k v first memory
  local default_log log_type has_size=0 has_files=0 default_runtime
  args=() command=() log_capped=0 new_volume=''

  # The environment goes in a file, so its values don't show in the list of processes.
  cp "$tmp/env" "$tmp/env.new"
  # A newer image with another default KLUE_DATA mustn't move the data.
  if ! grep '^KLUE_DATA=' "$tmp/env.new" >/dev/null; then
    v=$(iins "$target_id" '{{range .Config.Env}}{{println .}}{{end}}' | sed -n 's/^KLUE_DATA=//p' | tail -n 1)
    [ "${v:-/data}" = "$data_dir" ] || echo "KLUE_DATA=$data_dir" >>"$tmp/env.new"
  fi
  [ -s "$tmp/env.new" ] && args+=(--env-file "$tmp/env.new")

  # Ports.
  while IFS=$US read -r p ip hp; do
    case $ip in *:*) ip="[$ip]" ;; esac
    if [ -n "$ip" ]; then spec=$ip:$hp:$p; elif [ -n "$hp" ]; then spec=$hp:$p; else spec=$p; fi
    args+=(-p "$spec")
  done < <(cins "$cid" '{{range $p, $b := .HostConfig.PortBindings}}{{range $b}}{{$p}}^{{.HostIp}}^{{.HostPort}}{{println}}{{end}}{{end}}' | lines)

  # The network it's made on; the others are connected once it's made.
  case $net_mode in
    '' | default | bridge) ;;
    host | none | container:* | ns:*) args+=(--network "$net_mode") ;;
    *)
      args+=(--network "$net_mode")
      while read -r v; do args+=(--network-alias "$v"); done < <(aliases "$net_mode")
      while IFS=$US read -r p ip; do
        [ -n "$p" ] && args+=(--ip "$p")
        [ -n "$ip" ] && args+=(--ip6 "$ip")
      done < <(addresses "$net_mode")
      ;;
  esac

  # Volumes and folders: -v as it was given, then the other mounts as what they are, so
  # the volumes Docker named itself are used again.
  covered=$'\n'
  while read -r v; do
    args+=(-v "$v")
    IFS=: read -r src dst _ <<EOF
$v
EOF
    covered="$covered${dst:-$src}"$'\n'
  done < <(cins "$cid" '{{range .HostConfig.Binds}}{{println .}}{{end}}' | lines)
  while read -r v; do
    v=${v%:ro} v=${v%:rw}
    covered="$covered$(cins "$v" '{{range .Mounts}}{{println .Destination}}{{end}}')"$'\n'
  done < <(cins "$cid" '{{range .HostConfig.VolumesFrom}}{{println .}}{{end}}' | lines)
  while IFS=$US read -r t v src dst ro prop; do
    case $covered in *$'\n'"$dst"$'\n'*) continue ;; esac
    case $t in
      volume) spec=type=volume,source=$v,target=$dst ;;
      bind)
        spec=type=bind,source=$src,target=$dst
        case $prop in '' | rprivate) ;; *) spec=$spec,bind-propagation=$prop ;; esac ;;
      tmpfs) spec=type=tmpfs,target=$dst ;;
      *) continue ;;
    esac
    [ "$ro" = false ] && spec=$spec,readonly
    args+=(--mount "$spec")
  done <"$tmp/mounts"
  if [ "$data_kind" = layer ]; then
    # Kept inside the container until now: it moves to a volume of its own.
    new_volume=klue-data
    dk volume inspect "$new_volume" >/dev/null 2>&1 && new_volume=$server-data
    dk volume inspect "$new_volume" >/dev/null 2>&1 && new_volume=$server-data-$(date +%Y%m%d%H%M%S)
    args+=(-v "$new_volume:$data_dir")
  fi

  # Restarts, and Docker's log of it.
  [ "$restart" != no ] && args+=(--restart "$restart_spec")
  [ "$autoremove" = true ] && args+=(--rm)
  log_type=$(cins "$cid" '{{.HostConfig.LogConfig.Type}}')
  default_log=$(dk info --format '{{.LoggingDriver}}' 2>/dev/null)
  [ -n "$log_type" ] && [ "$log_type" != "$default_log" ] && args+=(--log-driver "$log_type")
  while read -r v; do
    args+=(--log-opt "$v")
    case $v in max-size=*) has_size=1 ;; max-file=*) has_files=1 ;; esac
  done < <(cins "$cid" '{{range $k, $v := .HostConfig.LogConfig.Config}}{{$k}}={{$v}}{{println}}{{end}}' | lines)
  if [ "$log_type" = json-file ] && [ $has_size = 0 ]; then
    # Uncapped, Docker's log grows until the disk is full: 3 files of 10 MB at most.
    args+=(--log-opt max-size=10m)
    [ $has_files = 0 ] && args+=(--log-opt max-file=3)
    log_capped=1
  fi

  # What was changed from the image's own settings.
  if [ "$(cins "$cid" '{{json .Config.Entrypoint}}')" != "$(iins "$old_id" '{{json .Config.Entrypoint}}')" ]; then
    first=1
    while IFS= read -r v; do
      if [ $first = 1 ]; then args+=(--entrypoint "$v") first=0; else command+=("$v"); fi
    done < <(cins "$cid" '{{range .Config.Entrypoint}}{{println .}}{{end}}' | lines)
    [ $first = 1 ] && args+=(--entrypoint '')
    while IFS= read -r v; do command+=("$v"); done < <(cins "$cid" '{{range .Config.Cmd}}{{println .}}{{end}}' | lines)
  elif [ "$(cins "$cid" '{{json .Config.Cmd}}')" != "$(iins "$old_id" '{{json .Config.Cmd}}')" ]; then
    while IFS= read -r v; do command+=("$v"); done < <(cins "$cid" '{{range .Config.Cmd}}{{println .}}{{end}}' | lines)
  fi
  for k in User:--user WorkingDir:--workdir StopSignal:--stop-signal Domainname:--domainname; do
    v=$(cins "$cid" "{{.Config.${k%%:*}}}")
    [ -n "$v" ] && [ "$v" != "$(iins "$old_id" "{{.Config.${k%%:*}}}")" ] && args+=("${k#*:}" "$v")
  done
  v=$(cins "$cid" '{{with .Config.StopTimeout}}{{.}}{{end}}')
  [ -n "$v" ] && args+=(--stop-timeout "$v")
  [ "$(cins "$cid" '{{.Config.Tty}}')" = true ] && args+=(--tty)
  [ "$(cins "$cid" '{{.Config.OpenStdin}}')" = true ] && args+=(--interactive)
  v=$(cins "$cid" '{{.Config.Hostname}}')
  case $net_mode in
    host | container:* | ns:*) ;;
    *) [ -n "$v" ] && [ "$v" != "$short_id" ] && args+=(--hostname "$v") ;;
  esac
  if [ "$(cins "$cid" '{{json .Config.Healthcheck}}')" != "$(iins "$old_id" '{{json .Config.Healthcheck}}')" ]; then
    healthcheck
  fi
  while IFS=$US read -r k v; do
    case $k in com.docker.compose.*) continue ;; esac
    args+=(--label "$k=$v")
  done < <(cins "$cid" '{{range $k, $v := .Config.Labels}}{{$k}}^{{$v}}{{println}}{{end}}' | lines |
    grep -vxF -f <(iins "$old_id" '{{range $k, $v := .Config.Labels}}{{$k}}^{{$v}}{{println}}{{end}}' | lines))

  # Options given as lists. Each is read on its own: Docker fails a whole template over
  # one field it doesn't have.
  for k in CapAdd:--cap-add CapDrop:--cap-drop SecurityOpt:--security-opt GroupAdd:--group-add Dns:--dns DnsSearch:--dns-search DnsOptions:--dns-option ExtraHosts:--add-host VolumesFrom:--volumes-from Links:--link; do
    while IFS= read -r v; do
      # Links are shown as /other:/server/alias; --link wants other:alias.
      [ "${k#*:}" = --link ] && v=${v#/} v=${v%%:*}:${v##*/}
      args+=("${k#*:}" "$v")
    done < <(cins "$cid" "{{range .HostConfig.${k%%:*}}}{{println .}}{{end}}" | lines)
  done
  while IFS= read -r v; do args+=(--sysctl "$v"); done < <(cins "$cid" '{{range $k, $v := .HostConfig.Sysctls}}{{$k}}={{$v}}{{println}}{{end}}' | lines)
  while IFS= read -r v; do args+=(--ulimit "$v"); done < <(cins "$cid" '{{range .HostConfig.Ulimits}}{{.Name}}={{.Soft}}:{{.Hard}}{{println}}{{end}}' | lines)
  while IFS= read -r v; do args+=(--device "$v"); done < <(cins "$cid" '{{range .HostConfig.Devices}}{{.PathOnHost}}:{{.PathInContainer}}:{{.CgroupPermissions}}{{println}}{{end}}' | lines)
  while IFS= read -r v; do args+=(--tmpfs "$v"); done < <(cins "$cid" '{{range $k, $v := .HostConfig.Tmpfs}}{{$k}}{{if $v}}:{{$v}}{{end}}{{println}}{{end}}' | lines)

  # The rest, one by one.
  [ "$(hc Privileged)" = true ] && args+=(--privileged)
  [ "$(hc ReadonlyRootfs)" = true ] && args+=(--read-only)
  [ "$(hc Init)" = true ] && args+=(--init)
  [ "$(hc PublishAllPorts)" = true ] && args+=(--publish-all)
  [ "$(hc OomKillDisable)" = true ] && args+=(--oom-kill-disable)
  memory=$(hc Memory)
  [ -n "$memory" ] && args+=(--memory "${memory}b")
  v=$(hc MemorySwap)
  [ -n "$v" ] && [ -n "$memory" ] && args+=(--memory-swap "$v")
  v=$(hc MemoryReservation)
  [ -n "$v" ] && args+=(--memory-reservation "${v}b")
  v=$(hc MemorySwappiness)
  [ -n "$v" ] && [ "$v" != -1 ] && args+=(--memory-swappiness "$v")
  v=$(hc NanoCpus)
  [ -n "$v" ] && args+=(--cpus "$(printf '%d.%09d' $((v / 1000000000)) $((v % 1000000000)))")
  for k in CpuShares:--cpu-shares CpuPeriod:--cpu-period CpuQuota:--cpu-quota CpusetCpus:--cpuset-cpus CpusetMems:--cpuset-mems OomScoreAdj:--oom-score-adj PidMode:--pid UTSMode:--uts UsernsMode:--userns CgroupParent:--cgroup-parent; do
    v=$(hc "${k%%:*}")
    [ -n "$v" ] && args+=("${k#*:}" "$v")
  done
  v=$(hc PidsLimit)
  [ "${v:-0}" -gt 0 ] 2>/dev/null && args+=(--pids-limit "$v")
  v=$(hc ShmSize)
  [ -n "$v" ] && [ "$v" != 67108864 ] && args+=(--shm-size "${v}b")
  v=$(hc IpcMode)
  case $v in '' | private | shareable) ;; *) args+=(--ipc "$v") ;; esac
  v=$(hc Runtime) default_runtime=$(dk info --format '{{.DefaultRuntime}}' 2>/dev/null)
  [ -n "$v" ] && [ "$v" != "${default_runtime:-runc}" ] && args+=(--runtime "$v")
}

# One of the server's host options; nothing when it isn't set. Docker may read these from
# its JSON, where a 0 or false still counts as set.
hc() {
  local v
  v=$(cins "$cid" "{{with .HostConfig.$1}}{{.}}{{end}}")
  case $v in 0 | false | '<nil>' | '<no value>') v='' ;; esac
  printf '%s' "$v"
}

# A network's aliases for the server, without the ones Docker gives every container.
aliases() {
  cins "$cid" "{{with index .NetworkSettings.Networks \"$1\"}}{{range .Aliases}}{{println .}}{{end}}{{end}}" | lines | grep -vxF -e "$short_id" -e "$server"
}

# The fixed addresses the server has on a network, as IPv4^IPv6. Docker shows an address
# that isn't set as "invalid IP".
addresses() {
  local v4 v6
  cins "$cid" "{{with index .NetworkSettings.Networks \"$1\"}}{{with .IPAMConfig}}{{.IPv4Address}}^{{.IPv6Address}}{{println}}{{end}}{{end}}" | lines |
    while IFS=$US read -r v4 v6; do
      case $v4 in *' '*) v4='' ;; esac
      case $v6 in *' '*) v6='' ;; esac
      [ -n "$v4$v6" ] && printf '%s%s%s\n' "$v4" "$US" "$v6"
    done
}

# The health check, when it isn't the image's.
healthcheck() {
  local test=() v interval timeout start retries
  while IFS= read -r v; do test+=("$v"); done < <(cins "$cid" '{{with .Config.Healthcheck}}{{range .Test}}{{println .}}{{end}}{{end}}' | lines)
  case ${test[0]} in
    NONE) args+=(--no-healthcheck); return ;;
    CMD-SHELL) args+=(--health-cmd "${test[1]}") ;;
    CMD) args+=(--health-cmd "${test[*]:1}") ;;
  esac
  IFS=$US read -r interval timeout start retries < <(cins "$cid" '{{with .Config.Healthcheck}}{{.Interval}}^{{.Timeout}}^{{.StartPeriod}}^{{.Retries}}{{end}}')
  for v in "--health-interval=$interval" "--health-timeout=$timeout" "--health-start-period=$start"; do
    case ${v#*=} in '' | 0 | 0s) ;; *[0-9]) args+=("${v}ns") ;; *) args+=("$v") ;; esac
  done
  [ "${retries:-0}" != 0 ] && args+=(--health-retries "$retries")
}

# Says how the server was started.
describe() {
  local v p ip hp extra
  say ""
  say "${bold}Klue Server${plain}  $server, ${old_version:-an older version}, $status"
  row Image "$ref"
  case $data_kind in
    volume)
      v="the volume $data_name"
      case $data_name in *[!0-9a-f]*) ;; *) [ ${#data_name} = 64 ] && v="a volume Docker named itself (${data_name:0:12}…)" ;; esac
      row Data "$data_dir, in $v" ;;
    bind) row Data "$data_source on this machine, which is $data_dir in the container" ;;
    tmpfs) row Data "$data_dir, in memory: it's lost whenever the container stops" ;;
    layer) row Data "$data_dir, inside the container itself${new_volume:+. It moves to a volume, $new_volume}" ;;
    *) row Data "$data_dir, in a $data_kind mount" ;;
  esac
  if [ "$net_mode" = host ]; then
    row Port "$port, on the machine's own network"
  else
    v=''
    while IFS=$US read -r p ip hp; do
      p=${p%/tcp}
      case $ip in
        '' | 0.0.0.0 | ::) v="$v${v:+, }${hp:-any} → $p" ;;
        *) v="$v${v:+, }${hp:-any} → $p, on $ip only" ;;
      esac
    done < <(cins "$cid" '{{range $p, $b := .HostConfig.PortBindings}}{{range $b}}{{$p}}^{{.HostIp}}^{{.HostPort}}{{println}}{{end}}{{end}}' | lines)
    [ "$port" != 8443 ] && v="${v:-none published}, KLUE_PORT=$port"
    row Port "${v:-none published}"
  fi
  case $net_mode in '' | default | bridge | host) v='' ;; *) v=$net_mode ;; esac
  for p in "${networks[@]}"; do v="$v${v:+, }$p"; done
  [ -n "$v" ] && row Network "$v"
  [ "$restart" != no ] && row Restart "$restart_spec"
  v=$(sed 's/=.*//' "$tmp/env" | grep -vx -e KLUE_PORT -e KLUE_DATA | listed)
  [ -n "$v" ] && row Variables "$v"
  extra=$(printf '%s\n' "${args[@]}" | grep -e '^--' | grep -vx -e --env-file -e --network -e --network-alias -e --ip -e --ip6 -e --mount -e --restart -e --log-driver -e --log-opt | sort | uniq -c | awk '{ printf "%s%s%s", (NR > 1 ? ", " : ""), $2, ($1 > 1 ? " ×" $1 : "") }')
  [ ${#command[@]} -gt 0 ] && extra="$extra${extra:+, }runs with: ${command[*]}"
  [ -n "$extra" ] && row Also "$extra"
  [ "$log_capped" = 1 ] && row Log "Docker's log of it has no cap: the new one keeps 30 MB at most"
}

# The docker commands that make the new container, with the environment's values left out.
show_commands() {
  local a out="docker create --name $server"
  for a in "${args[@]}"; do
    if [ "$a" = "$tmp/env.new" ]; then
      out="$out <file with $(sed 's/=.*//' "$tmp/env.new" | listed)>"
    else
      out="$out $(printf '%q' "$a")"
    fi
  done
  out="$out $(printf '%q' "$target")"
  for a in "${command[@]}"; do out="$out $(printf '%q' "$a")"; done
  say "  $out"
  for a in "${networks[@]}"; do say "  docker network connect $a $server"; done
}

backup_path() {
  local dir=${backup_dir:-${HOME:-/root}/klue-backups}
  (umask 077 && mkdir -p "$dir") || die "Can't make $dir for the backup; say where with --backup-dir."
  backup=$dir/$server${old_version:+-$old_version}-$(date +%Y%m%d-%H%M%S).tar
}

# Copies the data out of the (stopped) server into the backup file.
back_up() {
  say "Backing up the data…"
  (umask 077 && dk cp "$cid:$data_dir" - >"$backup.part") 2>"$tmp/cp.err" || die "Couldn't back up $data_dir: $(last_line "$tmp/cp.err")"
  tar -tf "$backup.part" 2>/dev/null | grep -xF "$data_base/key" >/dev/null || die "The backup of $data_dir has no key in it, so it isn't where the server keeps its data."
  mv "$backup.part" "$backup" || die "Couldn't keep the backup at $backup."
  ok "Backed up to $backup ($(du -h "$backup" | cut -f1))"
}

# A file of the data in a container, or in the backup, as a checksum.
sum_in() { dk cp "$1:$data_dir/$2" - 2>/dev/null | tar -xOf - "$2" 2>/dev/null | cksum; }
sum_backup() { tar -xOf "$backup" "$data_base/$1" 2>/dev/null | cksum; }

# Makes sure the new container sees the data, copying the backup in if it doesn't, and
# stops if it sees other data.
ensure_data() {
  local now
  now=$(sum_in "$1" key)
  if [ "$now" = "$(printf '' | cksum)" ]; then
    say "Putting the data in the new container…"
    dk cp -a - "$1:$data_parent" <"$backup" 2>"$tmp/cp.err" || die "Couldn't copy the data into the new container: $(last_line "$tmp/cp.err")"
    now=$(sum_in "$1" key)
  fi
  [ "$now" = "$(sum_backup key)" ] || die "The new container would see other data than $server did, with another key."
}

# Whether a started container answers, and keeps running.
wait_ready() {
  local i=0
  while [ $i -lt 60 ]; do
    case $(cins "$1" '{{.State.Status}}^{{.RestartCount}}') in
      running"$US"0) dk exec "$1" klue-server health >/dev/null 2>&1 && break ;;
      created"$US"* | restarting"$US"0) ;;
      *) return 1 ;;
    esac
    sleep 1
    i=$((i + 1))
  done
  [ $i -lt 60 ] || return 1
  sleep 3
  [ "$(cins "$1" '{{.State.Status}}^{{.RestartCount}}')" = "running${US}0" ]
}

# Whether a container has the backup's key and certificate, the ones the apps know.
same_key() {
  [ "$(sum_in "$1" key)" = "$(sum_backup key)" ] && [ "$(sum_in "$1" cert.pem)" = "$(sum_backup cert.pem)" ]
}

connect() {
  local spec=() v6 v
  while read -r v; do spec+=(--alias "$v"); done < <(aliases "$1")
  while IFS=$US read -r v v6; do
    [ -n "$v" ] && spec+=(--ip "$v")
    [ -n "$v6" ] && spec+=(--ip6 "$v6")
  done < <(addresses "$1")
  dk network connect "${spec[@]}" "$1" "$2" >/dev/null 2>"$tmp/connect.err"
}

# The options that aren't the same in the new container: anything not carried over.
differences() {
  local mounts nets
  cins "$1" '{{json .HostConfig}}' | members >"$tmp/old.options"
  cins "$2" '{{json .HostConfig}}' | members >"$tmp/new.options"
  awk -F"$US" -v skip=" Binds Mounts LogConfig Links ContainerIDFile " '
    NR == FNR { a[$1] = $2; k[$1] = 1; next }
    { b[$1] = $2; k[$1] = 1 }
    END { for (n in k) if (a[n] != b[n] && index(skip, " " n " ") == 0) print n }' "$tmp/old.options" "$tmp/new.options"
  mounts='{{range .Mounts}}{{.Destination}}^{{.Type}}^{{.Name}}^{{.Source}}^{{.RW}}{{println}}{{end}}'
  cins "$1" "$mounts" | lines | sort >"$tmp/old.mounts"
  cins "$2" "$mounts" | lines | sort >"$tmp/new.mounts"
  [ -z "$(comm -23 "$tmp/old.mounts" "$tmp/new.mounts")" ] || echo Mounts
  nets='{{range $n, $e := .NetworkSettings.Networks}}{{println $n}}{{end}}'
  [ "$(cins "$1" "$nets" | lines | sort)" = "$(cins "$2" "$nets" | lines | sort)" ] || echo Networks
}

# Makes the new container beside the old one, without starting it, and checks it has the
# same options. Sets new_id.
make_new() {
  local diffs v
  new_id=$(dk create --name "$server-updating" "${args[@]}" "$target" "${command[@]}" 2>"$tmp/create.err") ||
    die "Docker wouldn't make the new container: $(last_line "$tmp/create.err")"
  for v in "${networks[@]}"; do
    connect "$v" "$new_id" || die "Couldn't connect the new container to the network $v: $(last_line "$tmp/connect.err")"
  done
  diffs=$(differences "$cid" "$new_id" | sort | listed)
  if [ -n "$diffs" ]; then
    note "Some of $server's options aren't the same in the new container: $diffs (as docker inspect $server names them)."
    if [ "$dry" = 1 ]; then
      :
    elif [ "$yes" = 1 ] && [ "$force" = 0 ]; then
      die "Nothing changed. To update all the same, run this again with --force."
    else
      ask "Go ahead anyway?" n || die "Nothing changed."
    fi
  fi
}

# Replaces the server with the new container.
replace() {
  in_flight=1
  if [ "$autoremove" = true ] && [ "$status" = running ]; then
    # Made with --rm, it goes as soon as it stops.
    back_up
  fi
  [ "$status" = paused ] && dk unpause "$cid" >/dev/null 2>&1
  case $status in
    running | restarting | paused)
      say "Stopping $server…"
      dk stop -t 30 "$cid" >/dev/null 2>"$tmp/stop.err" || die "Docker couldn't stop $server: $(last_line "$tmp/stop.err")" ;;
  esac
  [ -s "$backup" ] || back_up
  ensure_data "$new_id"
  if exists "$cid"; then
    dk rename "$cid" "$server-before-update" || die "Couldn't rename $server out of the way."
    renamed=1
    if [ "$restart" != no ]; then
      # So Docker doesn't start it again while it waits.
      dk update --restart no "$cid" >/dev/null && restart_changed=1
    fi
  fi
  dk rename "$new_id" "$server" || die "Couldn't give the new container the name $server."
  say "Starting ${target_version:-the new version}…"
  started=1
  dk start "$new_id" >/dev/null 2>"$tmp/start.err" || die "Docker couldn't start the new version: $(last_line "$tmp/start.err")"
  wait_ready "$new_id" || die "The new version didn't start properly."
  same_key "$new_id" || die "The new version doesn't have the server's key."
  in_flight=0
  exists "$cid" && dk rm "$cid" >/dev/null
}

# Puts the old server back when the update fails or is stopped.
roll_back() {
  local back='' v
  say ""
  note "Putting $server back as it was…"
  if [ "$started" = 1 ] && [ -n "$new_id" ]; then
    logs_of "$new_id" 25 >"$tmp/last.log"
    if [ -s "$tmp/last.log" ]; then
      say "  The new version's last words:"
      cat "$tmp/last.log"
    fi
  fi
  if [ "$mode" = compose ]; then
    compose_roll_back
    return
  fi
  [ -n "$new_id" ] && dk rm -f "$new_id" >/dev/null 2>&1
  [ -n "$new_volume" ] && dk volume rm "$new_volume" >/dev/null 2>&1
  if exists "$cid"; then
    if [ "$started" = 1 ] && [ "$data_kind" != layer ]; then
      # The new version may have changed the files.
      dk cp -a - "$cid:$data_parent" <"$backup" 2>/dev/null || note "Couldn't put the backed-up data back; it's in $backup."
    fi
    [ "$renamed" = 1 ] && dk rename "$cid" "$server"
    [ "$restart_changed" = 1 ] && dk update --restart "$restart_spec" "$cid" >/dev/null
    back=$cid
  elif [ -s "$backup" ]; then
    # Made with --rm, it went when it stopped: it's made again from the old image.
    if back=$(dk create --name "$server" "${args[@]}" "$old_id" "${command[@]}" 2>/dev/null); then
      for v in "${networks[@]}"; do connect "$v" "$back"; done
      dk cp -a - "$back:$data_parent" <"$backup" 2>/dev/null
    fi
  fi
  case $status in
    running | restarting | paused)
      [ -n "$back" ] && dk start "$back" >/dev/null 2>&1 && [ "$(cins "$back" '{{.State.Status}}')" = running ] && back_ok=1 ;;
    *) [ -n "$back" ] && back_ok=1 ;;
  esac
  rolled_back
}

compose_roll_back() {
  local c
  # The compose file's image is the old one again, and Compose makes the container anew.
  if [ -n "$edit_kept" ] && [ -s "$edit_kept" ]; then
    cat "$edit_kept" >"$edit_file" && say "  $edit_file asks for $edit_from again."
  else
    dk tag "$old_id" "$target" >/dev/null 2>&1
  fi
  "${compose[@]}" up --no-start --no-deps "${no_pull[@]}" "$service" >/dev/null 2>&1
  c=$(compose_container)
  if [ -n "$c" ] && [ "$started" = 1 ]; then
    dk cp -a - "$c:$data_parent" <"$backup" 2>/dev/null || note "Couldn't put the backed-up data back; it's in $backup."
  fi
  case $status in running | restarting | paused) "${compose[@]}" start "$service" >/dev/null 2>&1 ;; esac
  [ -n "$c" ] && [ "$(cins "$c" '{{.Image}}')" = "$old_id" ] && back_ok=1
  rolled_back
}

rolled_back() {
  if [ "$back_ok" = 1 ]; then
    ok "$server is back on ${old_version:-the version it had}, with its data as it was."
    [ -s "$backup" ] && say "  The backup made before trying is $backup."
  else
    note "$server couldn't be put back by itself. ${backup:+Its data is backed up in $backup. }$DOCS says how to go back by hand."
  fi
}

compose_container() {
  dk ps -aq --no-trunc --filter "label=com.docker.compose.project=$project" --filter "label=com.docker.compose.service=$service" --filter "label=com.docker.compose.oneoff=False" | head -n 1
}

# Updates a server Docker Compose made, through Docker Compose.
compose_update() {
  local f f_hits newest file hits n saved=$IFS
  edit_file='' edit_from='' edit_kept=''
  if dk compose version >/dev/null 2>&1; then
    compose=("$DOCKER" compose) no_pull=(--pull never)
  elif command -v docker-compose >/dev/null 2>&1; then
    compose=(docker-compose) no_pull=()
  else
    die "Docker Compose made $server, and it isn't installed here. Install it, or run this with --no-compose to replace the container directly."
  fi
  compose+=(--project-name "$project")
  [ -n "$compose_dir" ] && compose+=(--project-directory "$compose_dir")
  set -f
  IFS=,
  for f in $compose_files; do
    [ -f "$f" ] || die "Docker Compose made $server from $f, which isn't on this machine (Portainer and the like keep their own). Update it there, or run this with --no-compose."
    compose+=(-f "$f")
  done
  for f in $compose_env; do [ -f "$f" ] && compose+=(--env-file "$f"); done
  IFS=$saved
  set +f
  [ -z "$image$version" ] || die "Docker Compose made $server, so its image is the compose file's: change the image: line of $service there, then run this again."

  target=$("${compose[@]}" config --images "$service" 2>/dev/null | lines | head -n 1)
  [ -n "$target" ] || target=$ref
  if [ "$pull" = 1 ]; then
    say "Getting $target…"
    "${compose[@]}" pull "$service" >/dev/null 2>"$tmp/pull.err" || die "Couldn't get $target: $(last_line "$tmp/pull.err")"
  fi
  target_id=$(iins "$target" '{{.Id}}') || die "There's no image $target on this machine."
  target_version=$(image_version "$target_id")

  # A version in the compose file: offer the newest instead.
  split_ref "$target"
  if is_version "${ref_tag#v}" && [ -z "$ref_digest" ] && fetch "$ref_repo:latest"; then
    newest=$(image_version "$ref_repo:latest")
    if [ -n "$newest" ] && older "${target_version:-${ref_tag#v}}" "$newest"; then
      n=$ref_repo:$newest
      [ "${ref_tag#v}" = "$ref_tag" ] || n=$ref_repo:v$newest
      hits=0 file=''
      set -f
      IFS=,
      for f in $compose_files; do
        f_hits=$(grep -c -F "$target" "$f")
        [ "$f_hits" -gt 0 ] && hits=$((hits + f_hits)) file=$f
      done
      IFS=$saved
      set +f
      if [ "$hits" != 1 ]; then
        say ""
        say "The compose file asks for $target, and $newest is the newest. To update, change $service's image to $n in ${file:-$compose_files}, then run this again."
        exit 0
      fi
      # Changed once the update goes ahead, and put back if it doesn't work.
      edit_file=$file edit_from=$target
      fetch "$n" || die "Couldn't get $n: $(last_line "$tmp/pull.err")"
      target=$n
      target_id=$(iins "$target" '{{.Id}}') || die "There's no image $target on this machine."
      target_version=$newest
    fi
  fi

  args=() command=() log_capped=0 new_volume=''
  describe
  row Compose "$service, in $compose_files"
  if [ "$target_id" = "$old_id" ] && [ "$force" = 0 ]; then
    say ""
    ok "$server is up to date${old_version:+ ($old_version)}."
    exit 0
  fi
  row New "${target_version:-a newer version} ($target)"
  [ -n "$edit_file" ] && row Changes "$edit_file asks for $edit_from; it'll ask for $target"
  say ""
  [ "$data_kind" = layer ] && note "The compose file gives $data_dir no volume, so the data only lives in the container: the update copies it into the new one. A volume for $data_dir in the compose file keeps it safe."
  if [ "$dry" = 1 ]; then
    say "It would stop $service, back up $data_dir, and have Docker Compose make it anew:"
    say "  docker compose up -d --no-deps $service"
    say "Nothing changed (--dry-run)."
    exit 0
  fi
  say "The server stops and its data is backed up, then Docker Compose starts the new version with the same data, and it's checked to answer with the same key. If it doesn't, the old one is put back. The apps reconnect by themselves."
  ask "Update $server to ${target_version:-the new version}?" || die "Nothing changed."
  backup_path

  mode=compose in_flight=1
  if [ -n "$edit_file" ]; then
    edit_kept=${backup%.tar}-$(basename "$edit_file")
    cp -p "$edit_file" "$edit_kept" || die "Couldn't keep a copy of $edit_file."
    if ! awk -v old="$edit_from" -v new="$target" '{ i = index($0, old); if (i) $0 = substr($0, 1, i - 1) new substr($0, i + length(old)) } 1' "$edit_file" >"$tmp/compose.yml" ||
      ! cat "$tmp/compose.yml" >"$edit_file"; then
      die "Couldn't change $edit_file."
    fi
    ok "$edit_file asks for $target now (a copy of it as it was is $edit_kept)"
  fi
  case $status in
    running | restarting | paused)
      say "Stopping $server…"
      "${compose[@]}" stop -t 30 "$service" >/dev/null 2>"$tmp/stop.err" || die "Docker Compose couldn't stop $service: $(last_line "$tmp/stop.err")" ;;
  esac
  back_up
  set -- up --no-start --no-deps
  [ "$force" = 1 ] && set -- "$@" --force-recreate
  "${compose[@]}" "$@" "${no_pull[@]}" "$service" >/dev/null 2>"$tmp/up.err" || die "Docker Compose couldn't make the new container: $(last_line "$tmp/up.err")"
  new_id=$(compose_container)
  [ -n "$new_id" ] || die "Docker Compose didn't make the new container."
  ensure_data "$new_id"
  say "Starting ${target_version:-the new version}…"
  started=1
  "${compose[@]}" start "$service" >/dev/null 2>"$tmp/start.err" || die "Docker Compose couldn't start the new version: $(last_line "$tmp/start.err")"
  wait_ready "$new_id" || die "The new version didn't start properly."
  same_key "$new_id" || die "The new version doesn't have the server's key."
  in_flight=0
}

finish() {
  local code=$?
  trap '' INT TERM HUP
  if [ "$in_flight" = 1 ]; then
    in_flight=0
    roll_back
    code=1
  elif [ "$finished" != 1 ] && [ "$mode" = plain ] && [ -n "$new_id" ] && exists "$new_id"; then
    # Made to check the options, and not used.
    dk rm -f "$new_id" >/dev/null 2>&1
    [ -n "$new_volume" ] && dk volume rm "$new_volume" >/dev/null 2>&1
  fi
  [ -n "$backup" ] && rm -f "$backup.part"
  [ -n "$tmp" ] && rm -rf "$tmp"
  exit $code
}

main() {
  parse_args "$@"
  in_flight=0 started=0 renamed=0 restart_changed=0 back_ok=0 finished=0 mode=plain new_id='' backup='' tmp=''
  trap finish EXIT
  trap 'exit 130' INT
  trap 'exit 143' TERM
  trap 'exit 129' HUP
  tmp=$(mktemp -d 2>/dev/null || mktemp -d -t klue-update) || die "Can't make a temporary folder."

  check_docker
  find_server
  check_leftovers
  read_server
  [ -z "$swarm" ] || die "$server belongs to the Swarm service $swarm: update the service instead, with docker service update --image $OFFICIAL:latest $swarm"

  if [ -n "$project" ] && [ -n "$service" ] && [ "$use_compose" = 1 ]; then
    compose_update
  else
    pick_target
    build_args
    describe
    if [ "$target_id" = "$old_id" ] && [ "$force" = 0 ]; then
      say ""
      ok "$server is up to date${old_version:+ ($old_version)}."
      exit 0
    fi
    row New "${target_version:-a newer version} ($target)"
    say ""
    if [ -n "$target_version" ] && [ -n "$old_version" ] && older "$target_version" "$old_version"; then
      note "$target_version is older than $old_version, which may have changed the data in ways $target_version doesn't know. Going back is safer with the backup made before updating: $DOCS"
      ask "Go to $target_version anyway?" n || die "Nothing changed."
    fi
    make_new
    if [ "$dry" = 1 ]; then
      say "It would stop $server, back up $data_dir, and make the new container with:"
      show_commands
      say "Nothing changed (--dry-run)."
      exit 0
    fi
    say "The server stops and its data is backed up, then the new version starts with the same data, and it's checked to answer with the same key. If it doesn't, the old one is put back. The apps reconnect by themselves."
    ask "Update $server to ${target_version:-the new version}?" || die "Nothing changed."
    backup_path
    replace
  fi
  finished=1

  ok "$server is running ${target_version:-the new version}, with the same key: the apps reconnect by themselves."
  if [ "$keep_image" = 0 ] && [ "$old_id" != "$target_id" ] && [ -z "$(dk ps -aq --filter "ancestor=$old_id")" ]; then
    dk image rm "$old_id" >/dev/null 2>&1 && ok "Removed the old version's image"
  fi
  say ""
  say "The backup is $backup."
  say "It holds the server's key and the vault with the saved passwords: keep it private, and delete it once ${target_version:-the new version} works as it should."
  say "Update Klue on your computers too. Until a computer is updated, don't change the server's settings from it."
}

main "$@"
