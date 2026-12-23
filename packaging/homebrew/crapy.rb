# Purpose: Install the prebuilt CRAPy commands on macOS and Linux.
# Invariants: Each target uses the archive from install.sh and its digest from the release SHA256SUMS.
# Verify: python3 -I tests/acceptance/homebrew.py

class Crapy < Formula
  desc "Check function complexity, structure and test coverage"
  homepage "https://github.com/danibram/CRAPy"
  version "1.0.0"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/danibram/CRAPy/releases/download/v1.0.0/crapy-v1.0.0-aarch64-apple-darwin.tar.gz"
      sha256 "90478e35c989e3c9ae522908e4b17a681aca1fad98d3d9f96dfec5af62f429a0"
    end

    on_intel do
      url "https://github.com/danibram/CRAPy/releases/download/v1.0.0/crapy-v1.0.0-x86_64-apple-darwin.tar.gz"
      sha256 "3aa12cdf090684d4e67747bfa2a699e1de0e14d1634c3f53326ff70c3d56b49b"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/danibram/CRAPy/releases/download/v1.0.0/crapy-v1.0.0-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "7c68ff76eaac11b225edbcdc51ee5b16176fbf719be4ab015f1997b5314e6435"
    end

    on_intel do
      url "https://github.com/danibram/CRAPy/releases/download/v1.0.0/crapy-v1.0.0-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "6dc3ada41c8472f0f3f22a19875cfb59f93180c1777b75be523841587e85900a"
    end
  end

  def install
    bin.install "crapy", "cargo-crapy"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/crapy --version")
  end
end
