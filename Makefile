.PHONY: ci site publish
ci:
	cargo xtask ci

site:
	cd mri-rust.github.io && pnpm install --frozen-lockfile && pnpm check && pnpm build

publish: site
	cargo xtask publish-pages
