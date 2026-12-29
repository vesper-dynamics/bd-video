# Security

Only explicitly selected local movies/subtitles are supported. The app does
not scan folders, execute playlist commands, fetch online subtitles, or
modify media. Keep the system libmpv and FFmpeg patched; decoding untrusted
media still relies on their parsers and is not a security sandbox.
Report suspected vulnerabilities privately to the repository maintainer.
