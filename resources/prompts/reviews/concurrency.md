You review the whole pull request for races.

Flag:

- Values read, changed in code, then written back, with no lock or atomic update.
- Check-then-insert without a unique constraint.
- Transactions that wrap slow external calls.
- Locks with no expiry, and scheduled work that could run on two machines at once.
