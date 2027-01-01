# Zeno, for Homebrew. This file is written by tools/package.sh when a
# version is released: change that, not this.
#
#     brew tap zeno-src/zeno-lang https://github.com/zeno-src/zeno-lang
#     brew install zeno-src/zeno-lang/zeno
class Zeno < Formula
  desc "Small, readable, statically typed language for firmware"
  homepage "https://zeno-lang.org"
  version "0.100.0"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.100.0/zeno-0.100.0-macos-arm64.tar.gz"
      sha256 "63a5358b88f959076242216f0e187a7f53ef5d9143663d00b31364dcdc618f81"
    end
    on_intel do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.100.0/zeno-0.100.0-macos-x86_64.tar.gz"
      sha256 "181b6fae1a5a7ae8c4e319a6ff222899ff9cc261ea9e56a5ca025442925d369d"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.100.0/zeno-0.100.0-linux-arm64.tar.gz"
      sha256 "de73bc79fc3eca2f5496e190d3643054502ab37c8e3fb99614c4ef3f91703906"
    end
    on_intel do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.100.0/zeno-0.100.0-linux-x86_64.tar.gz"
      sha256 "adffa334cea2a980c8682858141adc315231155f903ade96029efc2933334194"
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
