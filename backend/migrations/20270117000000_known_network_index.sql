-- Finds a known network without its user: when strangers have used up the sign-ins of the whole instance,
-- networks somebody signed in from go on with a reserve (see the rate limiting rules in the architecture).
-- Forward only. A released migration is never edited.

CREATE INDEX login_known_networks_network_idx ON login_known_networks (network_hash, last_success_at);
