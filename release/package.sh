#!/usr/bin/env bash
# Put the built app together with all it needs to run, into target/dist. Run `mise run build` first.
#
# release/package.sh windows-x86_64|macos-aarch64
set -euo pipefail
cd "$(dirname "$0")/.."

platform=$1
version=$(release/version.sh)
file=target/dist/pianosh-$version-$platform.zip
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

ship=$work/pianosh
mkdir -p "$ship/models"
cp -R LICENSE THIRD_PARTY_LICENSES.md licenses "$ship"

# collect <target>, for the licenses of the Rust libraries
collect() {
  node release/licenses.mjs "$1" "$ship/licenses/Rust-libraries.txt"
}

onnxruntime=https://github.com/microsoft/onnxruntime/releases/download
nuget=https://api.nuget.org/v3-flatcontainer
tar=tar
case $platform in
  windows-x86_64)
    collect x86_64-pc-windows-msvc
    # The one of Windows can read and write zip files. The one of Git, which comes first in the path, cannot.
    tar=/c/Windows/System32/tar.exe
    fetch $nuget/microsoft.ml.onnxruntime.directml/1.24.4/microsoft.ml.onnxruntime.directml.1.24.4.nupkg \
      57e9f11b73437bef7a309496135d4c1f96b1a8e9ddba60013fa27bfc1d788681 "$work/onnxruntime.zip"
    fetch $nuget/microsoft.ai.directml/1.15.4/microsoft.ai.directml.1.15.4.nupkg \
      4e7cb7ddce8cf837a7a75dc029209b520ca0101470fcdf275c1f49736a3615b9 "$work/directml.zip"
    mkdir "$work/onnxruntime" "$work/directml"
    "$tar" -xf "$work/onnxruntime.zip" -C "$work/onnxruntime"
    "$tar" -xf "$work/directml.zip" -C "$work/directml"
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
  macos-aarch64)
    collect aarch64-apple-darwin
    name="onnxruntime-osx-arm64-1.24.4"
    fetch "$onnxruntime/v${name##*-}/$name.tgz" \
      93787795f47e1eee369182e43ed51b9e5da0878ab0346aecf4258979b8bba989 "$work/onnxruntime.tgz"
    tar -xzf "$work/onnxruntime.tgz" -C "$work"
    cp -L "$work/$name/lib/libonnxruntime.dylib" "$ship/models"
    cp "$work/$name/ThirdPartyNotices.txt" "$ship/licenses/ONNXRuntime-ThirdPartyNotices.txt"
    # Python calls this a wheel. It is a zip file.
    fetch https://files.pythonhosted.org/packages/b7/36/87398c782af00f7f49efbff0b2e17f650b22788939e9b440a3e576ff73db/onnxruntime_ep_webgpu-0.6.0-py3-none-macosx_14_0_universal2.whl \
      a4cb7f57f74dcebf6b420413dbc6c7624fa8153ff546dbff2a21109935274cc5 "$work/webgpu.zip"
    mkdir "$work/webgpu"
    tar -xf "$work/webgpu.zip" -C "$work/webgpu"
    cp "$work/webgpu/onnxruntime_ep_webgpu/libonnxruntime_providers_webgpu.dylib" "$ship/models"
    cp "$work/webgpu/onnxruntime_ep_webgpu-0.6.0.dist-info/licenses/ThirdPartyNotices.txt" \
      "$ship/licenses/ONNXRuntime-WebGPU-ThirdPartyNotices.txt"
    ;;
  *)
    echo "Unknown platform: $platform" >&2
    exit 1
    ;;
esac

case $platform in
  windows-*)
    # The app looks for its resources beside the executable.
    cp target/release/pianosh.exe "$ship"
    "$tar" --format zip -cf "$file" -C "$work" pianosh
    resources=pianosh
    expected=(pianosh/{pianosh.exe,{msvcp140,msvcp140_1,vcruntime140,vcruntime140_1}.dll,models/{onnxruntime,DirectML}.dll}
      pianosh/licenses/DirectML{,-ThirdPartyNotices}.txt)
    ;;
  macos-*)
    cargo tauri bundle --bundles app --config "{\"bundle\":{\"resources\":{\"../$ship/\":\"\"}}}"
    app=target/release/bundle/macos/pianosh.app
    codesign --verify --deep --strict --verbose=2 "$app"
    ditto -c -k --sequesterRsrc --keepParent "$app" "$file"
    resources=pianosh.app/Contents/Resources
    expected=(pianosh.app/Contents/MacOS/pianosh "$resources"/models/libonnxruntime{,_providers_webgpu}.dylib
      "$resources/licenses/ONNXRuntime-WebGPU-ThirdPartyNotices.txt")
    ;;
esac

licenses=(LICENSE THIRD_PARTY_LICENSES.md licenses/* licenses/{ONNXRuntime-ThirdPartyNotices,Rust-libraries}.txt)
expected+=("${licenses[@]/#/$resources/}")
# The tar of Windows ends its lines with \r\n.
packed=$("$tar" -tf "$file" | tr -d '\r')
for name in "${expected[@]}"; do
  if ! grep -qxF "$name" <<< "$packed"; then
    echo "::error::$name is missing in $file." >&2
    exit 1
  fi
done
