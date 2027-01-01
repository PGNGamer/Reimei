Reimei website
==============

A static site: index.html plus the assets folder. No build step, no database.

To host it
  Copy this folder to the web server and point the server's site root at it.
  Any static web server works. Two common ones:

    Caddy (gets HTTPS certificates by itself), in the Caddyfile:
        your-domain.example {
            root * /srv/reimei-website
            file_server
        }

    nginx, in a server block:
        root /srv/reimei-website;
        index index.html;

To serve the downloads from your own server
  Near the end of index.html there is a block named DOWNLOADS with three addresses.
  Put ReimeiUSBCreator.exe (and the ISO, if you want to offer it) in a "downloads"
  folder next to index.html and change the addresses, for example:
        creator: "downloads/ReimeiUSBCreator.exe",
  The USB Creator itself finds Reimei's files through installer/media/index.json
  in the GitHub repository; change the address there to move those too.

Fonts load from Google Fonts. Without internet access to it the page falls back
to the system's fonts and still works.
