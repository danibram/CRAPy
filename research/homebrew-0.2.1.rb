# Purpose: Install the prebuilt CRAPy commands on macOS and Linux.
# Invariants: Each target uses the archive from install.sh and its digest from the release SHA256SUMS.
# Verify: python3 -I tests/acceptance/cr019.py -v Formula

class Crapy < Formula
  desc "Check function complexity, structure and test coverage"
  homepage "https://github.com/danibram/CRAPy"
  version "0.2.1"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/danibram/CRAPy/releases/download/v0.2.1/crapy-v0.2.1-aarch64-apple-darwin.tar.gz"
      sha256 "36c35b017103415fb7ec2a3f3e34df32b19c6cd0362e19ee1040250ea11d9628"
    end

    on_intel do
      url "https://github.com/danibram/CRAPy/releases/download/v0.2.1/crapy-v0.2.1-x86_64-apple-darwin.tar.gz"
      sha256 "d5590048e02171d71a18c2a1194088024c8578c892f13437c646dccd11a3ed52"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/danibram/CRAPy/releases/download/v0.2.1/crapy-v0.2.1-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "496820cba1f662e676e0762a7afaad9bba4ef5f98667d5adcefd8695120fb5e6"
    end

    on_intel do
      url "https://github.com/danibram/CRAPy/releases/download/v0.2.1/crapy-v0.2.1-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "e993ecc79fa33794b82392ed6bf89514c3a2fcbd0b1b87d589f864adc073fa61"
    end
  end

  def install
    bin.install "crapy", "cargo-crapy"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/crapy --version")
  end
end
