-- 0.23.0: one photo for a vehicle, and the switch for the whole instance.
-- Forward only. A released migration is never edited. Expand only: release 0.22.0 does not know the table and the
-- column; it leaves them as they are.

-- Apart from the vehicles, so that no list of vehicles ever reads a picture.
CREATE TABLE vehicle_photos (
    vehicle_id   uuid        PRIMARY KEY REFERENCES vehicles (id) ON DELETE CASCADE,
    -- Another one with every new picture: the address of the picture and its ETag.
    version      uuid        NOT NULL DEFAULT uuidv7(),
    -- Always a JPEG written by the server itself, never the bytes that were sent.
    picture      bytea       NOT NULL
                 CONSTRAINT vehicle_photos_size CHECK (octet_length(picture) BETWEEN 1 AND 524288),
    created_at   timestamptz NOT NULL DEFAULT now()
);
-- A JPEG gets no smaller: PostgreSQL need not try.
ALTER TABLE vehicle_photos ALTER COLUMN picture SET STORAGE EXTERNAL;

ALTER TABLE instance_settings
    ADD COLUMN photos_enabled boolean NOT NULL DEFAULT true;
