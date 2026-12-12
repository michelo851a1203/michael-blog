# 蘋果章魚 MichaelHo 的技術手記
.PHONY: dev assets images test e2e lighthouse lambda deploy sync

BUCKET ?= apple-octopus-blog-content

dev:            ## run locally on http://localhost:3000 with ./content
	cargo run

assets:         ## rebuild CSS/JS/htmx/shaders into static/ (needs Node)
	cd web && npm ci && node build.mjs

images:         ## regenerate avatar/icons/og image (needs ImageMagick)
	./web/images.sh

test:           ## Rust unit + HTTP integration tests
	cargo test

e2e:            ## cross-browser, axe a11y, keyboard & RWD tests (Chrome, Firefox, WebKit, devices)
	cd e2e && npm ci && npx playwright install chromium firefox webkit && npx playwright test

lighthouse:     ## Lighthouse mobile+desktop on key pages (server must run on :3000)
	cd e2e && node lighthouse.mjs

lambda:         ## build the arm64 Lambda bootstrap (needs cargo-lambda)
	cargo lambda build --release --arm64

deploy:         ## build + deploy with AWS SAM (needs deploy/samconfig.toml)
	cd deploy && sam build --beta-features && sam deploy --config-file samconfig.toml

# Publishes committed content/ changes FROM..TO (default: last production deployment..HEAD) from
# git, without listing the bucket. DRY_RUN=1 prints the plan; FROM=--full re-uploads everything.
sync:           ## publish committed content/ changes to S3 (posts appear within CACHE_TTL_SECS)
	@from="$(FROM)"; [ -n "$$from" ] || from=$$(deploy/last-deployed-sha.sh); \
	  [ -n "$$from" ] || { echo "no production deployment found: pass FROM=<commit> or FROM=--full"; exit 1; }; \
	  deploy/sync-content.sh $(if $(DRY_RUN),--dry-run) $(BUCKET) "$$from" $(or $(TO),HEAD)
