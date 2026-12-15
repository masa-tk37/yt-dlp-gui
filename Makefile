.PHONY: release test clean

APP_BUNDLE := target/release/bundle/osx/yt-dlp GUI.app

# --format osx: without it cargo-bundle also builds a DMG and may leave the image mounted.
release:
	cd crates/app && MACOSX_DEPLOYMENT_TARGET=26.0 cargo bundle --release --format osx
	@echo "Built $(APP_BUNDLE)"

test:
	cargo test --workspace

clean:
	cargo clean
