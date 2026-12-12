# Privacy Policy for Filo

*Last updated: December 12, 2026*

**Filo** ("the Application") is a local-first desktop file organizer developed by **Tu Hoang** (`https://github.com/hntu1995/Filo`). Your privacy is fundamental to Filo's design.

## 1. Data Stored Locally on Your Device

Filo stores all application data strictly on your own Windows PC inside your user AppData folder (`%APPDATA%\Filo`):
- **Rules & Preferences (`rules.json`)**: Watched folder paths, rule definitions, theme/accent choice, and language preference.
- **Activity & Undo History (`filo.db`)**: A local SQLite database recording automated file actions so you can inspect or undo moves/renames, plus folder-entry timestamps (`Date Added`).
- **Download Source Inspection**: When you enable a rule checking `Download Domain` or `Download Source URL`, Filo reads the local Windows NTFS `Zone.Identifier` stream attached to files already on your disk.

## 2. Zero Telemetry or Tracking

Filo does **not** collect, transmit, sell, or share analytics, crash telemetry, usage statistics, file lists, or personal files with the developer or any third party.

## 3. Optional AI Rule Generation

By default, Filo's **Smart Rule Wizard** runs **100% offline** using the built-in rule compiler and never sends data over the network.

If you explicitly choose to configure an external AI provider in **Settings** (such as Google Gemini or an OpenAI-compatible endpoint):
- Your API key is stored locally inside `%APPDATA%\Filo\rules.json` on your machine.
- Requests are sent directly from your PC to the endpoint you configured, and **only** when you click **Generate** inside the Smart Rule Wizard.
- Those requests contain only your text prompt and, if you explicitly selected sample files, short metadata/text previews of those selected files.
- If you choose **Local Ollama**, all AI inference stays completely on your local machine.

## 4. Permissions & Capabilities

Filo runs as a desktop utility (`runFullTrust` in MSIX builds) solely so it can monitor folders you explicitly add and perform file organization actions (move, copy, rename, ZIP, Recycle Bin) that you configure.

## 5. Contact

If you have questions about this Privacy Policy, please open an issue at:
https://github.com/hntu1995/Filo/issues
