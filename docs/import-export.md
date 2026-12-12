# Import and export

Open **Import** from the Collections sidebar menu. Drop or choose files and
folders, or paste an OpenAPI document, Postman JSON, or a cURL command.
Request Eagle reads Postman Collection v2.0 and v2.1 files and Git-connected
Postman workspace and collection folders.

To import a remote OpenAPI 3 or Swagger 2 document, paste its HTTP or HTTPS
link and select **Import URL**. Relative server URLs resolve against the
downloaded document's address after redirects. For a local or pasted document
with a relative server, open the imported collection's **Variables** and
set `base_url` to the full API server URL. The converter uses the first
top-level server. External references and per-operation servers are outside
the current OpenAPI import support.

Use **Export to Postman** in a collection's sidebar menu or in an environment
editor. The export uses saved data. A collection exports as Postman Collection
v2.1 JSON and preserves the folder and HTTP request order, scripts, variables,
supported auth and inheritance, and explicit redirect and SSL settings.
Import the JSON in Postman or in Request Eagle. Individual requests can still
be copied as cURL from the request editor.

When switching environments in Postman, check that each URL starts with
`https://{{host}}` for a bare host variable or `{{base_url}}` for a variable
that already includes the scheme. Postman treats dots in `:name` path
variables as suffixes. Rename those variables before sending.

The export dialog reports skipped gRPC and WebSocket requests, unsupported
JWT auth and timeout or cookie overrides, and body files that need to be
reattached. Keyring credentials stay local. Marked secret values and literals
in auth credential fields and common credential headers and query parameters
are cleared. Standalone variable references in credential fields are kept.
Review the JSON before sharing. For example, secrets written into ordinary
variables, custom headers, URL paths, bodies or scripts can still appear.
Check custom credential names that come from variables in another
environment. Export clears literals from header and query fields whose
names it cannot resolve from the collection.
