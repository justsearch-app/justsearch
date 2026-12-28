#!/bin/sh
# Makes the test sounds of this folder anew with ffmpeg 7 or 8: 62 seconds of silence with one tone of 440 Hz from
# second 59.5 to second 60.5, so that it lies across two minutes (alac.m4a: two seconds, the tone in the middle; pieces.m4a: ten). Run it here.
set -e
tone="aevalsrc=if(between(t\,59.5\,60.5)\,0.5*sin(2*PI*440*t)\,0):s=16000:d=62"
to() { out=$1; shift; ffmpeg -v error -y -f lavfi -i "$tone" -bitexact -map_metadata -1 "$@" "$out"; }
to mp3.mp3 -c:a libmp3lame -b:a 8k
to aac.m4a -c:a aac -b:a 8k
to aac.aac -c:a aac -b:a 8k
to alac.m4a -ss 59 -t 2 -c:a alac
to vorbis.ogg -c:a libvorbis -q:a 0
to opus.opus -c:a libopus -b:a 6k
to flac.flac -c:a flac
to adpcm.wav -ar 4000 -c:a adpcm_ima_wav
to old.wma -t 1 -c:a wmav2 -b:a 24k
to pieces.m4a -ss 52 -t 10 -ar 32000 -c:a aac -b:a 16k -movflags +frag_keyframe+empty_moov -frag_duration 4000000
to speex.ogg -t 1 -c:a libspeex
