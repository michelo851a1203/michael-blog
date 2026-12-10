#!/usr/bin/env bash
# One-time wiring for CI/CD + custom domain (safe to re-run; every step is idempotent).
#
#   1. GitHub OIDC deploy roles   (CloudFormation stack <STACK>-github)
#   2. ACM certificate for DOMAIN  (same region as the stack; validated via Cloudflare DNS)
#   3. GitHub Actions variables / secrets so a push to main deploys everything
#
# Needs: aws (logged in), gh (logged in), jq, curl.
# Usage:
#   export CLOUDFLARE_API_TOKEN=...   # Zone → DNS → Edit, scoped to DOMAIN's zone
#   AWS_PROFILE=... deploy/setup-domain.sh octoapple.dev <content-bucket>
set -euo pipefail

DOMAIN=${1:?usage: setup-domain.sh <domain> <content-bucket>}
BUCKET=${2:?usage: setup-domain.sh <domain> <content-bucket>}
REGION=${AWS_REGION:-ap-east-2}
STACK=${STACK_NAME:-apple-octopus-blog}
REPO=${GITHUB_REPO:-$(gh repo view --json nameWithOwner -q .nameWithOwner)}
: "${CLOUDFLARE_API_TOKEN:?export CLOUDFLARE_API_TOKEN (Zone → DNS → Edit for $DOMAIN)}"

cf() { curl -fsS -H "Authorization: Bearer $CLOUDFLARE_API_TOKEN" -H "Content-Type: application/json" "$@"; }
CF=https://api.cloudflare.com/client/v4
ZONE_ID=$(cf "$CF/zones?name=$DOMAIN" | jq -r '.result[0].id // empty')
[ -n "$ZONE_ID" ] || { echo "Cloudflare zone $DOMAIN not found for this token" >&2; exit 1; }
echo "• Cloudflare zone $DOMAIN = $ZONE_ID"

# --- 1. OIDC roles ----------------------------------------------------------------------------
oidc_arn="arn:aws:iam::$(aws sts get-caller-identity --query Account --output text):oidc-provider/token.actions.githubusercontent.com"
if aws iam get-open-id-connect-provider --open-id-connect-provider-arn "$oidc_arn" >/dev/null 2>&1; then
  make_provider=false
else
  make_provider=true
fi
# Repos with immutable OIDC subjects send repo:<owner>@<id>/<repo>@<id>:… instead of repo:<owner>/<repo>:…
SUB_PREFIX=$(gh api "repos/$REPO/actions/oidc/customization/sub" -q 'if .use_immutable_subject then .sub_claim_prefix else "" end' 2>/dev/null || true)
echo "• Deploying $STACK-github (create OIDC provider: $make_provider)"
aws cloudformation deploy --region "$REGION" --stack-name "$STACK-github" \
  --template-file "$(dirname "$0")/github-oidc.yaml" --capabilities CAPABILITY_IAM --no-fail-on-empty-changeset \
  --parameter-overrides "GitHubRepo=$REPO" "ContentBucketName=$BUCKET" "StackName=$STACK" "CreateOidcProvider=$make_provider" \
    "GitHubSubPrefix=$SUB_PREFIX"
out() { aws cloudformation describe-stacks --region "$REGION" --stack-name "$STACK-github" \
  --query "Stacks[0].Outputs[?OutputKey=='$1'].OutputValue" --output text; }
DEPLOY_ROLE=$(out GitHubDeployRoleArn)
EXEC_ROLE=$(out CfnExecRoleArn)

# --- 2. ACM certificate (DNS validation through Cloudflare) -----------------------------------
CERT_ARN=$(aws acm list-certificates --region "$REGION" --certificate-statuses ISSUED PENDING_VALIDATION \
  --query "CertificateSummaryList[?DomainName=='$DOMAIN'].CertificateArn | [0]" --output text)
if [ -z "$CERT_ARN" ] || [ "$CERT_ARN" = None ]; then
  CERT_ARN=$(aws acm request-certificate --region "$REGION" --domain-name "$DOMAIN" \
    --validation-method DNS --query CertificateArn --output text)
  echo "• Requested certificate $CERT_ARN"
fi
for _ in $(seq 20); do  # ACM needs a few seconds before it exposes the validation record
  rec=$(aws acm describe-certificate --region "$REGION" --certificate-arn "$CERT_ARN" \
    --query 'Certificate.DomainValidationOptions[0].ResourceRecord' --output json)
  [ "$rec" != null ] && break; sleep 3
done
status=$(aws acm describe-certificate --region "$REGION" --certificate-arn "$CERT_ARN" --query Certificate.Status --output text)
if [ "$status" != ISSUED ]; then
  name=$(jq -r .Name <<<"$rec" | sed 's/\.$//'); value=$(jq -r .Value <<<"$rec" | sed 's/\.$//')
  if [ -z "$(cf "$CF/zones/$ZONE_ID/dns_records?type=CNAME&name=$name" | jq -r '.result[0].id // empty')" ]; then
    cf -X POST "$CF/zones/$ZONE_ID/dns_records" --data "$(jq -nc --arg n "$name" --arg c "$value" \
      '{type:"CNAME",name:$n,content:$c,ttl:300,proxied:false,comment:"ACM validation"}')" >/dev/null
    echo "• Added ACM validation CNAME $name"
  fi
  echo "• Waiting for ACM to issue the certificate (usually 1–5 min)…"
  aws acm wait certificate-validated --region "$REGION" --certificate-arn "$CERT_ARN"
fi
echo "• Certificate ISSUED: $CERT_ARN"

# --- 3. GitHub Actions settings ---------------------------------------------------------------
gh variable set AWS_DEPLOY_ROLE_ARN   -R "$REPO" --body "$DEPLOY_ROLE"
gh variable set AWS_CFN_EXEC_ROLE_ARN -R "$REPO" --body "$EXEC_ROLE"
gh variable set SITE_URL              -R "$REPO" --body "https://$DOMAIN"
gh variable set CUSTOM_DOMAIN_NAME    -R "$REPO" --body "$DOMAIN"
gh variable set CERTIFICATE_ARN       -R "$REPO" --body "$CERT_ARN"
gh variable set CLOUDFLARE_ZONE_ID    -R "$REPO" --body "$ZONE_ID"
gh secret set CONTENT_BUCKET          -R "$REPO" --body "$BUCKET"
gh secret set CLOUDFLARE_API_TOKEN    -R "$REPO" --body "$CLOUDFLARE_API_TOKEN"

cat <<EOF

Done. GitHub ($REPO) now holds everything the workflow needs.
Next: push to main (or Actions → CI/CD → Run workflow with force_deploy) and https://$DOMAIN goes live.
For local 'make deploy', add to deploy/samconfig.toml parameter_overrides:
  "SiteUrl=https://$DOMAIN",
  "CustomDomainName=$DOMAIN",
  "CertificateArn=$CERT_ARN",
EOF
