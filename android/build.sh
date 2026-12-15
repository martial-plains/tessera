#!/bin/sh
# Builds crate.apk. Needs a JDK, aapt2, zipalign, apksigner and d8 (or dalvik-exchange),
# and ANDROID_JAR pointing at an Android 34 android.jar.
set -e
cd "$(dirname "$0")"
: "${ANDROID_JAR:?Set ANDROID_JAR to platforms/android-34/android.jar}"
out=$(mktemp -d)
mkdir "$out/classes" "$out/gen"
aapt2 compile --dir res -o "$out/res.zip"
aapt2 link -I "$ANDROID_JAR" --manifest AndroidManifest.xml --java "$out/gen" -o "$out/base.apk" "$out/res.zip"
# No lambdas in the sources: dalvik-exchange cannot convert them.
javac -nowarn -source 8 -target 8 -encoding utf-8 -bootclasspath "$ANDROID_JAR" -d "$out/classes" $(find src "$out/gen" -name '*.java')
if command -v d8 >/dev/null; then
  d8 --min-api 26 --output "$out" $(find "$out/classes" -name '*.class')
else
  dalvik-exchange --dex --min-sdk-version=26 --output="$out/classes.dex" "$out/classes"
fi
(cd "$out" && zip -q base.apk classes.dex)
zipalign -f 4 "$out/base.apk" "$out/aligned.apk"
# Updates only install over the old app if signed with the same key, so keep this file.
[ -f personal.keystore ] || keytool -genkeypair -keystore personal.keystore -storepass cratekey -keypass cratekey \
  -alias crate -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=Tessera"
apksigner sign --ks personal.keystore --ks-pass pass:cratekey --out crate.apk "$out/aligned.apk"
rm -f crate.apk.idsig
rm -rf "$out"
echo "Built $(pwd)/crate.apk"
