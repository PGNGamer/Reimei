Reimei website
==============

A static site: index.html plus the assets folder. No build step, no database.

To host it
  Copy this folder to the web server and point the server's site root at it.
  Any static web server works. Two common ones:

    Caddy (gets HTTPS certificates by itself), in the Caddyfile:
        your-domain.example {
            root * /srv/reimei-site/website
            file_server
        }

    nginx, in a server block:
        root /srv/reimei-site/website;
        index index.html;

To keep it up to date by itself (on the server, as root)
  The site is kept in the GitHub repository, in the website folder. The files in
  "deploy" make the server fetch that folder every 30 minutes, so changes made
  there show up without uploading anything. It needs git and systemd.

    install -m 0755 deploy/reimei-website-update.sh /usr/local/bin/
    install -m 0644 deploy/reimei-website-update.service deploy/reimei-website-update.timer /etc/systemd/system/
    /usr/local/bin/reimei-website-update.sh            # first download, into /srv/reimei-site
    systemctl daemon-reload
    systemctl enable --now reimei-website-update.timer

  Then point the web server at /srv/reimei-site/website (not at this folder).
  To see what it did:  journalctl -u reimei-website-update.service
  If GitHub cannot be reached, the copy being served is left as it is.
  Note: an update replaces the whole folder, so keep your own changes (such as
  the DOWNLOADS addresses below) in the GitHub copy, not only on the server.

To serve the downloads from your own server
  Near the end of index.html there is a block named DOWNLOADS with three addresses.
  Put ReimeiUSBCreator.exe (and the ISO, if you want to offer it) in a "downloads"
  folder next to index.html and change the addresses, for example:
        creator: "downloads/ReimeiUSBCreator.exe",
  The USB Creator itself finds Reimei's files through installer/media/index.json
  in the GitHub repository; change the address there to move those too.

Fonts load from Google Fonts. Without internet access to it the page falls back
to the system's fonts and still works.
