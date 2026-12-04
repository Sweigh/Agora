# Files for the public releases repo

Copies of what lives in [Sweigh/Agora-releases](https://github.com/Sweigh/Agora-releases), the public repo the updater downloads from and where users report problems. Change them here, then copy them there.

- `.github/ISSUE_TEMPLATE/bug.yml`, `feature.yml`: the issue forms. Agora's Help page (`src/components/views/HelpView.tsx`, backend `services/support_service.rs`) opens them with the fields `version`, `game` and `environment` filled in. **Keep those field ids in both forms**: GitHub fills a form field from the URL parameter with the same id, and the backend only sends those three (`FIELDS`).
- `config.yml`: blank issues are off, so every report uses a form.
