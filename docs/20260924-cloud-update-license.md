# Cloud update authorization — 2026-09-24

GET/HEAD /vod-updates/* and /api/vod-updates/* (including POST check) require X-HVideo-Server-License, a Base64 Ed25519 server.lic from the server signing tool. Verify the canonical signed payload, product, server validity and independent cloudUpdate.enabled/expiresAt against UTC Unix seconds. Old server licenses lacking cloudUpdate do not authorize cloud downloads. Existing admin access tokens retain access. Health stays public for independent connectivity display. No database schema changes are required.

Issuer: D:/HVIDEO/server_license-tool. Native client: D:/HVIDEO/Hvideo_server. The private signing key remains only in the issuer; it is not bundled with the cloud or native server. The deployment test uses a synthetic machine license expiring after 30 minutes; fixtures in tests are already expired.

Deployment follows deploy-incremental.ps1. BuildOnly first, Docker Release tests, isolated MySQL regression via scripts/cloud-license-regression.py, then deploy and read-only production smoke checks. Runtime libmariadb3 remains pinned to 10.11.14. Backup image: license-server:before-cloud-grant-20260924; source archive: /opt/license-server-backups/cloud-grant-before-20260924.tar.

Production deployed successfully. Image sha256:68b5eae4062e935c23f6117bfaae904882f1d9c7c312049bdb8e5e7a78d725dd, running libmariadb3 10.11.14. Production read-only checks: health 200, unsigned/tampered catalog 403, signed catalog 200 and actual video Range 206. Fifteen Release tests and 11 isolated HTTP/MySQL regression groups passed.

Cleanup of /tmp/hvideo-cloud-smoke-20260924.lic and the local matching temporary proof/upload tar was rejected by automatic approval; no retry or workaround. The synthetic proof expires 2026-09-24 05:04:40 Asia/Shanghai and should be removed manually. Isolated regression container/database/user/files were cleaned successfully.
