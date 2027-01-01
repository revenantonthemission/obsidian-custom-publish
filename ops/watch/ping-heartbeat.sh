#!/usr/bin/env bash
# Tells an outside heartbeat service that a job ran, so that the service can
# raise an alarm when the job goes quiet. Two callers:
#   - the publish pipeline, after a publish that passed its checks ("ok")
#   - the scheduled watcher, with what it found ("ok" or "fail")
#
# Usage: ping-heartbeat.sh <ok|fail>
#
# The address is a secret (anyone who has it can silence the alarm), so it is
# never an argument and never printed. It comes from
#   HEARTBEAT_URL        the address itself (CI: a secret mapped into the env)
#   HEARTBEAT_URL_FILE   or a file whose first line is the address (the build
#                        machine: a file only its user can read)
# With neither, this does nothing and says so. Where each address is kept:
# docs/ops/monitoring.md
#
# "ok" requests the address as it is; "fail" requests <address>/fail, the
# convention of Healthchecks.io and compatible services.
#
# Monitoring must not break what it monitors: apart from a usage error (exit
# 2), this always exits 0, whether or not the service could be reached.
set -u

state=${1:-}
if [ "$#" -ne 1 ] || { [ "$state" != ok ] && [ "$state" != fail ]; }; then
  echo "usage: ping-heartbeat.sh <ok|fail>" >&2
  exit 2
fi

url=${HEARTBEAT_URL:-}
if [ -z "$url" ] && [ -n "${HEARTBEAT_URL_FILE:-}" ] && [ -r "${HEARTBEAT_URL_FILE}" ]; then
  IFS= read -r url < "${HEARTBEAT_URL_FILE}" || true
fi
# Drop a trailing carriage return and surrounding spaces from a hand-edited file.
url=${url%$'\r'}
url=${url#"${url%%[![:space:]]*}"}
url=${url%"${url##*[![:space:]]}"}

if [ -z "$url" ]; then
  echo "heartbeat: not configured, skipped"
  exit 0
fi
case "$url" in
  https://*[[:space:]]*)
    echo "heartbeat: the configured address is malformed, skipped" >&2
    exit 0
    ;;
  https://?*) ;;
  *)
    echo "heartbeat: the configured address is not https, skipped" >&2
    exit 0
    ;;
esac

if [ "$state" = fail ]; then
  url="${url%/}/fail"
fi

# -f: an HTTP error is a failure. -s without -S and stderr discarded: curl
# never gets to print the address. Retries cover a brief network blip.
if curl -fs -m 10 --retry 3 -o /dev/null -- "$url" 2>/dev/null; then
  echo "heartbeat: sent ($state)"
else
  echo "heartbeat: could not be delivered ($state)" >&2
fi
exit 0
