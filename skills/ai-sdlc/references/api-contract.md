# API and data contract

Read when Phase 2 writes `openapi.yaml` or `db-schema.md`, or when a change touches an endpoint or table in use.
A project that already has its own convention keeps it.

## Contract first

Agree these before any implementation code, with whoever consumes the API:

- request and response shapes: explicit types, required, optional and nullable marked, enum values explained
- every error code and when it occurs
- pagination (never an unbounded list), versioning, and the auth needed per endpoint
- dates in ISO 8601, ids as strings

In ai-sdlc the one mock data layer is served from this `openapi.yaml`.

## Error format

```json
{ "error": { "code": "BOOKING_EXPIRED", "message": "The booking has expired",
             "details": [{ "field": "bookingId", "message": "expired" }] } }
```

- `code`: a `DOMAIN_PROBLEM` constant kept in one shared file. `message`: safe to show, never a stack trace. `details`: optional, all field errors at once.
- One central handler produces it. FastAPI answers 422 for invalid input by default: override its handler to return 400 in this format.

| Situation | Status |
|---|---|
| Invalid input | 400 |
| Not signed in / no permission | 401 / 403 |
| Not found / expired for good | 404 / 410 |
| Duplicate or lost lock | 409 |
| Business rule broken | 422 |
| Unexpected failure | 500, generic message |

## Compatibility

Clients come to depend on everything they can observe, documented or not: field order, error wording, timing.

- New fields are optional. A changed type gets a new field name. Error codes are never renamed.
- Deprecate for at least one version before removing. Say what is not guaranteed.

## Data

- Tables are plural snake_case. Indexes are `idx_{table}_{columns}`. Foreign keys are `fk_{table}_{column}`: the column, not the referenced table, keeps two keys to one table apart.
- One migration per change, with a way back, and never edit one that has run. Put NOT NULL, UNIQUE and CHECK in the database, not only in code.
