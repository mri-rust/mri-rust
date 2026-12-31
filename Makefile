.PHONY: ci site publish
ci:
	bin/ci

site:
	cd mri-rust.github.io && pnpm install --frozen-lockfile && pnpm check && pnpm build

publish: site
	bin/publish-pages
