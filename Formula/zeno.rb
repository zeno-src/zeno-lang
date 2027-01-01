# Zeno, for Homebrew. This file is written by tools/package.sh when a
# version is released: change that, not this.
#
#     brew tap zeno-src/zeno-lang https://github.com/zeno-src/zeno-lang
#     brew install zeno-src/zeno-lang/zeno
class Zeno < Formula
  desc "Small, readable, statically typed language for firmware"
  homepage "https://zeno-lang.org"
  version "0.99.0"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.99.0/zeno-0.99.0-macos-arm64.tar.gz"
      sha256 "979c7e015f78da602e7cf403089ba23d3e8619f06148ed931a5322bcdb4dd791"
    end
    on_intel do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.99.0/zeno-0.99.0-macos-x86_64.tar.gz"
      sha256 "66849f89b7a0848c3fb832f2b84052f10e8c6606867bad6410a2598688f2df50"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.99.0/zeno-0.99.0-linux-arm64.tar.gz"
      sha256 "29aa20fa55b740c6b9b52f62073bd65f39d73554e9516404ea57bac479d24297"
    end
    on_intel do
      url "https://github.com/zeno-src/zeno-lang/releases/download/v0.99.0/zeno-0.99.0-linux-x86_64.tar.gz"
      sha256 "7eda58558ade3aa9d82584350a91abc196bbb71b0a03fc687dd3af1d853df660"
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
