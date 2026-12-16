# Changing the research data (user-approved only)

`assets/` and the original install are read-only (`assets.md`). This file holds the second
protection layer and the only way to change the data.

## The ACL
- `assets/` (not the original install, which the platform's launcher may need to update)
  carries an NTFS deny ACL for the user's account (write, append, delete, attributes,
  inherited by everything inside) plus a deny "delete child" on the repo folder itself, so
  `assets/` cannot be renamed or removed as a whole. Reads and copies out work normally.
- Check with `icacls assets` (first line shows `(DENY)`).

## Exception process
Only the user can approve changing research data (e.g. removing material that is forbidden
under the clean-room rules). Process:
1. Claude lists the exact files/folders and why, and asks.
2. The user approves and lifts the ACL from the repo root:
   `icacls assets /remove:d %USERNAME%` and `icacls . /remove:d %USERNAME%`.
3. Claude deletes exactly the approved items and verifies. Removed files are never named or
   recorded anywhere in the project (notes, docs, instructions or commit messages).
4. The user re-applies the ACL: `icacls assets /deny "%USERNAME%:(OI)(CI)(WD,AD,WEA,WA,DE,DC)"`
   and `icacls . /deny "%USERNAME%:(DC)"`, and checks it with `icacls assets`.
