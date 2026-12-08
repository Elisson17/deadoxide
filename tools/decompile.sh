#!/bin/sh
# Decompile the game's own classes from the pinned jar into ./decompiled (git-ignored, never committed).
# The Java text is the porting source: each Rust item names the class/method it follows, see tools/class_ledger.mjs.
#   sh tools/decompile.sh            uses $PZ_ROOT/projectzomboid.jar or ../projectzomboid.jar
#   sh tools/decompile.sh <jar>
# For a version upgrade (tools/version_upgrade.mjs): UPGRADE_JAR=1 DECOMPILE_OUT=decompiled-<version> sh tools/decompile.sh <new jar>
# decompiles a jar that is not the pinned one into another folder (the pinned ./decompiled is left alone).
cd "$(dirname "$0")/.." || exit 2
JAR="${1:-${PZ_ROOT:-..}/projectzomboid.jar}"
OUT="${DECOMPILE_OUT:-decompiled}"
VF_VER=1.11.1
VF_SHA=a615d07ddbbcd489369674f40e42df639c32be95410890b38f173d5c1e2ea39c
VF=target/tools/vineflower.jar

want=$(node -e 'console.log(require("./reference.lock.json").jar_sha256.toLowerCase())') || exit 2
have=$(sha256sum "$JAR" | cut -d' ' -f1)
if [ "$want" != "$have" ] && [ "$UPGRADE_JAR" != 1 ]; then
  echo "jar sha256 $have differs from reference.lock.json ($want): findings do not carry across builds" >&2
  exit 1
fi

mkdir -p target/tools
if [ ! -f "$VF" ]; then
  curl -sSfL -o "$VF" "https://repo1.maven.org/maven2/org/vineflower/vineflower/$VF_VER/vineflower-$VF_VER.jar" || exit 1
fi
[ "$(sha256sum "$VF" | cut -d' ' -f1)" = "$VF_SHA" ] || { echo "vineflower checksum mismatch" >&2; exit 1; }

rm -rf target/pzclasses "$OUT"
mkdir -p target/pzclasses "$OUT"
JAR_ABS=$(cd "$(dirname "$JAR")" && pwd)/$(basename "$JAR")
# Only packages written by the game's authors (and Kahlua with its luaj compiler fork, which the game ships inside its
# own jar); third-party libraries stay as a classpath for type resolution.
# -W with '**': some unzip builds (Git for Windows) never let '*' cross '/', which silently keeps only the top level.
(cd target/pzclasses && unzip -q -W "$JAR_ABS" 'zombie/**' 'se/krka/**' 'org/luaj/kahluafork/**' 'fmod/**' 'generation/**' 'astar/**' 'N3D/**' 'de/**' && jar cf ../pz-own.jar .) || exit 1
java -Xmx8g -jar "$VF" -thr=8 -log=WARN -e="$JAR_ABS" target/pz-own.jar "$OUT" > target/vineflower.log 2>&1 || { tail -20 target/vineflower.log; exit 1; }
echo "$(find "$OUT" -name '*.java' | wc -l) files, $(find "$OUT" -name '*.java' -print0 | xargs -0 cat | wc -l) lines in ./$OUT"
