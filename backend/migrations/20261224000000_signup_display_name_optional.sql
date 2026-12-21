-- The display name of a sign-up through the identity provider may be left empty on the
-- invitation page: the callback then uses the provider's name, else the username.
ALTER TABLE login_flows DROP CONSTRAINT login_flows_signup_check;
ALTER TABLE login_flows ADD CONSTRAINT login_flows_signup_check
    CHECK ((purpose = 'signup') = (invitation_id IS NOT NULL AND signup_username IS NOT NULL));
