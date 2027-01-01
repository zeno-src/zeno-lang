# Zeno, for Homebrew. This file is written by tools/package.sh when a
# version is released: change that, not this.
#
#     brew tap zeno-src/zeno-lang https://github.com/zeno-src/zeno-lang
#     brew install zeno-src/zeno-lang/zeno
class Zeno < Formula
  desc "Small, readable, statically typed language for firmware"
  homepage "https://zeno-lang.org"
  version "0.97.0"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.97.0/zeno-0.97.0-macos-arm64.tar.gz"
      sha256 "22c94c2aabbb800013ea8e3c4296a09f483f375b4b76b5725e039ac9f98ae5b4"
    end
    on_intel do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.97.0/zeno-0.97.0-macos-x86_64.tar.gz"
      sha256 "41cc403b7b4bec4a582c5bed314fdfe1153904ce5803f0cd0bb583a4f2cb6775"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.97.0/zeno-0.97.0-linux-arm64.tar.gz"
      sha256 "89f0917c03e91ce7e53b7615396601afd0b022954f2593d19669c6b8df6840df"
    end
    on_intel do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.97.0/zeno-0.97.0-linux-x86_64.tar.gz"
      sha256 "47da4b12404cffde626bac60b6bf763fdfb466ab59a39b31623c578079b697d4"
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
