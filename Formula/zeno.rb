# Zeno, for Homebrew. This file is written by tools/package.sh when a
# version is released: change that, not this.
#
#     brew tap zeno-src/zeno-lang https://github.com/zeno-src/zeno-lang
#     brew install zeno-src/zeno-lang/zeno
class Zeno < Formula
  desc "Small, readable, statically typed language for firmware"
  homepage "https://zeno-lang.org"
  version "0.101.0"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.101.0/zeno-0.101.0-macos-arm64.tar.gz"
      sha256 "170a4d88fae583155fbbdb9cbc3134a80145247a8bc699af071ed0d37e7c8ff4"
    end
    on_intel do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.101.0/zeno-0.101.0-macos-x86_64.tar.gz"
      sha256 "f99932ee67143044679b5608848df96d1dedb76ca86230374061f1097448da80"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.101.0/zeno-0.101.0-linux-arm64.tar.gz"
      sha256 "48fd4ef398e88807b0e8148115c059672ffd2f0d5254122f48353420d0c99653"
    end
    on_intel do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.101.0/zeno-0.101.0-linux-x86_64.tar.gz"
      sha256 "b0a8966ae3a4abf44589abf017b12a5b8bec77030708d3eb446d2c6b7afdd172"
    end
  end

  def install
    bin.install "zeno"
    # Zeno built for a browser, which `zeno build --web` looks for
    # beside `zeno`.
    bin.install "zeno.wasm" if File.exist?("zeno.wasm")
    doc.install "README.md", "docs"
    pkgshare.install "examples", "editors"
  end

  def caveats
    <<~EOS
      `zeno build` hands the C it writes to a C compiler, and `zeno fetch`
      gets packages with git. On macOS both come with Apple's command
      line tools: xcode-select --install
      The examples are in #{opt_pkgshare}/examples
    EOS
  end

  test do
    assert_equal "zeno #{version}", shell_output("#{bin}/zeno --version").strip
    assert_equal "Hello, Zeno!", shell_output("#{bin}/zeno run #{pkgshare}/examples/hello.zeno").strip
  end
end
