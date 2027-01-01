# Google sign-in for Echofern publishers

Listeners only use **Continue with Google**. This setup is for a maintainer building and distributing the desktop app.

1. Create an [Echofern project](https://console.cloud.google.com/projectcreate) and enable [YouTube Data API v3](https://console.cloud.google.com/apis/library/youtube.googleapis.com).
2. Open [Google Auth Platform](https://console.cloud.google.com/auth/overview). Configure branding, support contact, External audience and developer contact. Add the YouTube read-only scope `https://www.googleapis.com/auth/youtube.readonly`. Add your account as a test user.
3. Create a dedicated [Desktop app client](https://console.cloud.google.com/auth/clients). Use only that installed-app client. Never use web-server credentials, personal tokens or a service account.
4. Set the repository Actions variable `ECHOFERN_GOOGLE_CLIENT_ID` and Actions secret `ECHOFERN_GOOGLE_CLIENT_SECRET` for native desktop packages. Export the same two environment variables before a local release build. The compiled app includes both values. Google desktop clients are public clients, so the application uses PKCE and a loopback callback. Never print tokens or commit credentials.
5. Rebuild, test with the registered account, and verify read-only sync, reconnect and disconnect. Complete Google's publishing and verification requirements for the requested scope before opening access beyond test users. Rebuilding without credentials leaves existing authorized profiles intact.

See [Google's desktop OAuth guide](https://developers.google.com/identity/protocols/oauth2/native-app).
