#!/usr/bin/env bash
# Starts an image as TMA Cloud's compose file does and checks that every page comes out of it whole.
set -euo pipefail

image=${1:?usage: scripts/try-image.sh <image>}
name=tma-office-try-$$
trap 'docker rm -f "$name" >/dev/null 2>&1 || true' EXIT

fail() {
  echo "✗ $1" >&2
  docker logs "$name" >&2 || true
  exit 1
}

docker run -d --name "$name" -p 127.0.0.1::3200 "$image" >/dev/null
base=http://$(docker port "$name" 3200 | head -n1)

for _ in $(seq 1 30); do
  curl -fs "$base/health" >/dev/null 2>&1 && break
  sleep 1
done
docker exec "$name" tma-office healthcheck || fail "its own health check does not pass"

for page in word/edit word/view excel powerpoint pdf; do
  html=$(curl -fsS "$base/office/$page/") || fail "no $page page"
  # What the page loads, packed, since the image holds no plain copy of the large files.
  wasm=$(grep -oE "/office/$page/[A-Za-z0-9_-]+\.wasm" <<<"$html" | head -n1)
  [ -n "$wasm" ] || fail "the $page page loads no WebAssembly"
  for encoding in br gzip; do
    type=$(curl -fsS -o /dev/null -w '%{content_type}' -H "Accept-Encoding: $encoding" "$base$wasm") ||
      fail "no $encoding copy of $wasm"
    [ "$type" = application/wasm ] || fail "$wasm came as $type"
  done
  headers=$(curl -fsSI "$base/office/$page/")
  grep -qi "^content-security-policy: .*'sha256-" <<<"$headers" ||
    fail "the $page page has no security policy for its script"
done

curl -fsS -o /dev/null -H 'Accept-Encoding: gzip' "$base/office/fonts/arabic.ttf" || fail "no fonts"
curl -fsS -o /dev/null -H 'Accept-Encoding: gzip' "$base/office/dictionaries/es.dic" || fail "no dictionaries"
curl -fsS -o /dev/null "$base/office/pdf/models/text-detection.onnx" || fail "no models to read scanned pages with"
echo "✓ $image serves every page"
