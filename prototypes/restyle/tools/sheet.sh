#!/bin/sh
# sheet.sh <look> <out.jpg>: all ten screens of a look on one sheet
cd "$(dirname "$0")/../looks/$1/shots" && montage desktop.jpg command.jpg windows.jpg systems.jpg signal.jpg routines.jpg ai.jpg settings.jpg lock.jpg notices.jpg -tile 3x -geometry 860x+6+6 "$2"
