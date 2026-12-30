#!/usr/bin/env bash
# Put the built app together with all it needs to run, into target/dist. Run `mise run build` first.
#
# release/package.sh windows-x86_64|macos-aarch64|macos-x86_64
set -euo pipefail
cd "$(dirname "$0")/.."

# Address of the folder with the files in models.sha256. Nobody has decided yet where they are published.
models=

platform=$1
version=$(release/version.sh)
work=target/package
rm -rf "$work" target/dist
mkdir -p "$work" target/dist

checked() {
  if command -v shasum > /dev/null; then shasum -a 256 -c -; else sha256sum -c -; fi
}

# fetch <address> <sha256> <file>
fetch() {
  curl -sSfL --retry 3 -o "$3" "$1"
  echo "$2  $3" | checked
}

ship=$work/pianosh-$version
mkdir -p "$ship/models/song"
cp -R LICENSE THIRD_PARTY_LICENSES.md licenses "$ship"

onnxruntime=https://github.com/microsoft/onnxruntime/releases/download
nuget=https://api.nuget.org/v3-flatcontainer
case $platform in
  windows-x86_64)
    fetch $nuget/microsoft.ml.onnxruntime.directml/1.24.4/microsoft.ml.onnxruntime.directml.1.24.4.nupkg \
      57e9f11b73437bef7a309496135d4c1f96b1a8e9ddba60013fa27bfc1d788681 "$work/onnxruntime.zip"
    fetch $nuget/microsoft.ai.directml/1.15.4/microsoft.ai.directml.1.15.4.nupkg \
      4e7cb7ddce8cf837a7a75dc029209b520ca0101470fcdf275c1f49736a3615b9 "$work/directml.zip"
    unzip -q "$work/onnxruntime.zip" -d "$work/onnxruntime"
    unzip -q "$work/directml.zip" -d "$work/directml"
    # ONNX Runtime looks for DirectML in its own folder.
    cp "$work/onnxruntime/runtimes/win-x64/native/onnxruntime.dll" "$work/directml/bin/x64-win/DirectML.dll" "$ship/models"
    cp "$work/onnxruntime/ThirdPartyNotices.txt" "$ship/licenses/ONNXRuntime-ThirdPartyNotices.txt"
    cp "$work/directml/LICENSE.txt" "$ship/licenses/DirectML.txt"
    cp "$work/directml/ThirdPartyNotices.txt" "$ship/licenses/DirectML-ThirdPartyNotices.txt"
    # ONNX Runtime needs the C++ runtime, which not every Windows has. It is looked for beside the app.
    studio=$('/c/Program Files (x86)/Microsoft Visual Studio/Installer/vswhere.exe' -latest -products '*' -property installationPath | tr -d '\r')
    runtime=$(printf '%s\n' "$(cygpath -u "$studio")"/VC/Redist/MSVC/*/x64/Microsoft.VC*.CRT | sort -V | tail -n 1)
    cp "$runtime"/{msvcp140,msvcp140_1,vcruntime140,vcruntime140_1}.dll "$ship"
    ;;
  macos-*)
    case $platform in
      macos-aarch64)
        name="onnxruntime-osx-arm64-1.24.4"
        sum=93787795f47e1eee369182e43ed51b9e5da0878ab0346aecf4258979b8bba989
        ;;
      macos-x86_64)
        # The last version for Intel.
        name="onnxruntime-osx-x86_64-1.23.2"
        sum=d10359e16347b57d9959f7e80a225a5b4a66ed7d7e007274a15cae86836485a6
        ;;
    esac
    fetch "$onnxruntime/v${name##*-}/$name.tgz" "$sum" "$work/onnxruntime.tgz"
    tar -xzf "$work/onnxruntime.tgz" -C "$work"
    cp -L "$work/$name/lib/libonnxruntime.dylib" "$ship/models"
    cp "$work/$name/ThirdPartyNotices.txt" "$ship/licenses/ONNXRuntime-ThirdPartyNotices.txt"
    ;;
  *)
    echo "Unknown platform: $platform" >&2
    exit 1
    ;;
esac

if [ -z "$models" ]; then
  echo "::error::The converted models have no public source yet, and the app cannot analyse anything without them. Once it is decided where they are published, set 'models' in release/package.sh." >&2
  exit 1
fi
while read -r sum name; do
  fetch "$models/${name##*/}" "$sum" "$ship/models/$name"
done < release/models.sha256

# The app finds these files as its resources, which are beside the executable on Windows.
bundle() {
  cargo tauri bundle --bundles "$1" --config "{\"bundle\":{\"resources\":{\"../$ship/\":\"\"}}}"
}

file=target/dist/pianosh-$version-$platform
case $platform in
  windows-*)
    bundle nsis
    cp "target/release/bundle/nsis/pianosh_${version}_x64-setup.exe" "$file.exe"
    ;;
  macos-*)
    bundle app
    app=target/release/bundle/macos/pianosh.app
    (cd "$app/Contents/Resources/models" && checked) < release/models.sha256
    test -f "$app/Contents/Resources/models/libonnxruntime.dylib"
    codesign --verify --deep --strict --verbose=2 "$app"
    ditto -c -k --sequesterRsrc --keepParent "$app" "$file.zip"
    ;;
esac
