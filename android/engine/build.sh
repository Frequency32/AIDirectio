#!/bin/bash
# Builds the engine inside the container of build-image; called by ../build.sh. Takes the kinds of phone: arm64, and x86 for
# the virtual phone. Unchanged parts are kept in the volume, so only the first time takes long.
set -euo pipefail
here=$(dirname "$(realpath "$0")")
# llama.cpp b13876. To take a newer one, change both lines.
version=6ea86e84164929ef675bc0dbbfaef131f9117427
sum=ced3a394f0b9df4df7f8c0eebeb760f86eb393a70597292454d8dd57d8b09cf7
kept=/root/llama; source=$kept/llama.cpp-$version
if [ ! -d "$source" ]; then
  mkdir -p $kept; curl -sSfLo $kept/source.tgz https://github.com/ggml-org/llama.cpp/archive/$version.tar.gz
  echo "$sum  $kept/source.tgz" | sha256sum -c --quiet
  rm -rf $kept/new; mkdir $kept/new; tar -xzf $kept/source.tgz -C $kept/new; mv $kept/new/llama.cpp-$version "$source"; rm -r $kept/new $kept/source.tgz
fi
ndk=$(echo /opt/android/ndk/*)
one() { # kind, folder of Android, options
  cmake -G Ninja -S "$here" -B "$kept/$1" -DCMAKE_TOOLCHAIN_FILE="$ndk/build/cmake/android.toolchain.cmake" -DANDROID_ABI="$2" -DANDROID_PLATFORM=android-30 -DANDROID_STL=c++_static \
    -DCMAKE_BUILD_TYPE=Release -DCMAKE_C_FLAGS="-ffile-prefix-map=$kept=." -DCMAKE_CXX_FLAGS="-ffile-prefix-map=$kept=." -DLLAMA="$source" -DNAME="engine$1" "${@:3}" >"$kept/$1.log" 2>&1 \
    && cmake --build "$kept/$1" -j 8 --target "engine$1" >>"$kept/$1.log" 2>&1 || { tail -40 "$kept/$1.log"; return 1; }
  mkdir -p "$here/libs/$2"; cp "$kept/$1/libengine$1.so" "$here/libs/$2/"
}
mkdir -p $kept; all=()
for what in "$@"; do case $what in
  arm64)
    # One for each generation of phones: any, from about 2018 on, and from about 2022 on. The app takes the best.
    one 80 arm64-v8a -DGGML_CPU_ARM_ARCH=armv8-a & all+=($!)
    one 82 arm64-v8a -DGGML_CPU_ARM_ARCH=armv8.2-a+dotprod+fp16 & all+=($!)
    one 86 arm64-v8a -DGGML_CPU_ARM_ARCH=armv8.6-a+dotprod+fp16+i8mm & all+=($!) ;;
  x86) one x86 x86_64 -DGGML_SSE42=ON -DGGML_AVX=OFF -DGGML_AVX2=OFF -DGGML_BMI2=OFF -DGGML_FMA=OFF -DGGML_F16C=OFF & all+=($!) ;;
esac; done
for job in "${all[@]}"; do wait "$job"; done
ls -l "$here"/libs/*/*.so
