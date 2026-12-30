# Deleted entries

Deleted vehicles and fuel stops are kept in the database for 30 days and then deleted for good. A job inside the app does that
every hour, the first time 15 minutes after a start. A vehicle takes all its stops along. To see that the job runs, look for
`purge done` in the log: its first run after every start writes that line, also when there was nothing to delete.

- **A fuel stop** can be brought back with "Undo" in the message right after deleting it. Later the app has no way back.
- **A vehicle** cannot be brought back in the app. It disappears at once for everyone it is shared with.
- An older state is only in your [backups](Backups.md). A dump holds the whole database, so restoring one takes everyone's data
  back to that day.

Exports leave deleted entries out. Dumps made earlier still hold them until these dumps are pruned.

Old records go in the same way: entries of the audit log after a year, and invitations 90 days after they were used, revoked or ran out.
