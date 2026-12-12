#!/bin/bash
# "inspect" is read-only. The user runs "connect" explicitly in Terminal.
set -euo pipefail
export TAILSCALE_BE_CLI=1
mode=${1:?}
client=${2:?}
case "$mode" in inspect|connect) ;; *) exit 2 ;; esac
fail() { echo "$1" >&2; exit "${2:-1}"; }
read_client() {
    /usr/bin/perl -e 'alarm 8; exec @ARGV or die "Could not open Tailscale"' -- "$client" "$@"
}
read_status() {
    read_client status --json --peers=false | /usr/bin/perl -MJSON::PP -0777 -e '
        my $s = decode_json(<>);
        if ($s->{BackendState} ne "Running") {
            print STDERR "Connect Tailscale on this Mac and try again.\n"; exit 3
        }
        my $host = $s->{Self}{DNSName};
        my $owner = $s->{User}{$s->{Self}{UserID}}{LoginName};
        die "Sign in to Tailscale using the same personal account as your phone.\n"
            unless $host =~ /^[a-z0-9.-]+\.ts\.net\.?$/i && length($owner);
        print encode_json({host => $host, owner => $owner});
    '
}
read_port() {
    read_client serve status --json | /usr/bin/perl -MJSON::PP -0777 -e '
        my $config = decode_json(<>);
        die "Unexpected Tailscale configuration\n" if defined($config) && ref($config) ne "HASH";
        my %used;
        sub collect {
            my ($node) = @_;
            return unless ref($node) eq "HASH";
            for my $key (qw(TCP Web AllowFunnel)) {
                next unless defined $node->{$key};
                die "Unexpected Tailscale port configuration\n" unless ref($node->{$key}) eq "HASH";
                for my $address (keys %{$node->{$key}}) {
                    die "Unknown Tailscale address\n" unless $address =~ /(?:^|:)([0-9]+)$/;
                    $used{$1}=1;
                }
            }
            collect($_) for values %$node;
        }
        collect($config);
        for my $port (47833..47864) {
            unless ($used{$port}) { print $port; exit 0 }
        }
        die "All phone link ports are in use. Stop an unused link, then try again.\n";
    '
}
identity=$(read_status) || { failure=$?; fail 'Could not read your connection. Open Tailscale on this Mac and try again.' "$failure"; }
port=$(read_port) || fail 'Could not find a free private address. Check your Tailscale links and try again.'
expires_at=$(( $(/bin/date +%s) + 120 ))
details=$(/usr/bin/perl -MJSON::PP -0777 -e '
    my $d = decode_json(<STDIN>); $d->{port} = 0+$ARGV[0]; if ($ARGV[1]) { $d->{request} = $ARGV[1]; $d->{expiresAt} = 0+$ARGV[2]; }
    print encode_json($d)
' "$port" "${4:-}" "$expires_at" <<< "$identity")
if [[ "$mode" == inspect ]]; then
    echo "$details"
    exit 0
fi

sakina_pid=${3:?}
case "$sakina_pid" in ''|*[!0-9]*) exit 2 ;; esac
# Require this instance of Sakina to own the loopback listener before forwarding.
listener_ready() {
    /usr/sbin/lsof -nP -a -p "$sakina_pid" -i4TCP@127.0.0.1:47832 -sTCP:LISTEN -t >/dev/null 2>&1
}
printf '%s' "$details" | /usr/bin/pbcopy
echo 'Connection details are ready. Click “Use copied details” in Sakina within two minutes. This window will start your private phone link once Sakina is ready.'
while (( $(/bin/date +%s) < expires_at )); do
    listener_ready && break
    kill -0 "$sakina_pid" 2>/dev/null || fail 'Sakina closed. Open it again to connect your phone.'
    sleep 1
done
listener_ready || fail 'These details expired. Copy a new setup command in Sakina and run it in Terminal.'
next_port=$(read_port) || fail 'Could not recheck existing Tailscale links.'
[[ "$next_port" == "$port" ]] ||
    fail 'Another link just took this address. Stop sharing in Sakina and run setup again.'

echo 'Keep this window open. Tailscale will show an approval link here if private HTTPS needs to be enabled.'
"$client" serve --https="$port" http://127.0.0.1:47832 &
serve_pid=$!
trap 'kill "$serve_pid" 2>/dev/null || true' EXIT
trap 'exit 0' INT TERM HUP
# Validate HTTPS through the private address once the route is up. The actual
# phone connection is confirmed separately by Sakina's authenticated Today read.
host=$(/usr/bin/perl -MJSON::PP -0777 -ne 'print decode_json($_)->{host}' <<< "$details")
host=${host%.}
verified=false
for ((attempt=0; attempt<8; attempt++)); do
    kill -0 "$serve_pid" 2>/dev/null && listener_ready || break
    # Some Tailscale clients omit identity headers for the Mac's own requests.
    # In that case Sakina's owner check returns its specific 403 response.
    if reply=$(/usr/bin/curl --silent --noproxy '*' --proto '=https' --connect-timeout 2 --max-time 3 \
        --max-filesize 131072 "https://$host:$port/"); then
        case "$reply" in
            *"Pair this browser"*|*"Open the private Serve address from your configured Tailscale account."*)
                verified=true
                echo 'Private HTTPS is working on this Mac. Open the address on your iPhone to finish pairing.'
                break
                ;;
        esac
    fi
    sleep 1
done
if [[ "$verified" == false ]] && kill -0 "$serve_pid" 2>/dev/null; then
    echo 'This Mac could not verify the HTTPS link yet. Check any Tailscale approval above, then try opening the address on your phone.'
fi
while kill -0 "$serve_pid" 2>/dev/null && listener_ready; do sleep 2; done
if ! listener_ready; then exit 0; fi
wait "$serve_pid"
