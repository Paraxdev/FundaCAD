# Sourced by build-apk.sh and sign-apk.sh with $work set. Gives them fetch and the pinned build tools in $tools.
# fetch <file> <sha256> <folder>
fetch() {
  [ ! -d "$work/$3" ] || return 0
  curl -fsSL -o "$work/$1" "https://dl.google.com/android/repository/$1"
  echo "$2  $work/$1" | sha256sum -c -
  rm -rf "$work/$3.part"
  unzip -q "$work/$1" -d "$work/$3.part"
  mv "$work/$3.part"/* "$work/$3"
  rm -r "$work/$1" "$work/$3.part"
}
# Google publishes only SHA-1, b0b6376977657e8ad9b969bacf4093601da2c6fb. This is the SHA-256 of the same file.
fetch build-tools_r36_linux.zip 5d9ac77fb6ff43d9da518a337b4fcf8f9097113df531d99ccefe80ef7ce8250b build-tools-36
tools=$work/build-tools-36
