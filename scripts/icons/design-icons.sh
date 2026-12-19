#!/bin/sh
# usage: make.sh <dir>; one symbolic SVG per icon, from the design's mockup path data.
# GTK's SVG renderer draws only <path> elements, so circles and rects are written as paths.
out="$1"
w() { # name size body [stroke-width] [fill]
  printf '<svg xmlns="http://www.w3.org/2000/svg" width="%s" height="%s" viewBox="0 0 %s %s" fill="%s" stroke="#bebebe" stroke-width="%s" stroke-linecap="round" stroke-linejoin="round">\n%s\n</svg>\n' \
    "$2" "$2" "$2" "$2" "${5:-none}" "${4:-1.6}" "$3" > "$out/ggram-$1-symbolic.svg"
}
CIRC16_7='M2.5 7a4.5 4.5 0 0 0 9 0a4.5 4.5 0 0 0-9 0z'
C6='M2 8a6 6 0 0 0 12 0a6 6 0 0 0-12 0z'
w chats 24 '<path d="M6.5 4h11A2.5 2.5 0 0 1 20 6.5v8a2.5 2.5 0 0 1-2.5 2.5H11l-4.4 3.5a.4.4 0 0 1-.6-.3V17A2.5 2.5 0 0 1 4 14.5v-8A2.5 2.5 0 0 1 6.5 4z"/>' 1.8
w chats-filled 24 '<path d="M6.5 4h11A2.5 2.5 0 0 1 20 6.5v8a2.5 2.5 0 0 1-2.5 2.5H11l-4.4 3.5a.4.4 0 0 1-.6-.3V17A2.5 2.5 0 0 1 4 14.5v-8A2.5 2.5 0 0 1 6.5 4z"/>' 1.8 "#bebebe"
w contacts 24 '<path d="M12 4a3.75 3.75 0 0 1 0 7.5A3.75 3.75 0 0 1 12 4zM4.5 20c.3-3.7 3.4-6 7.5-6s7.2 2.3 7.5 6z"/>' 1.8
w contacts-filled 24 '<path d="M12 4a3.75 3.75 0 0 1 0 7.5A3.75 3.75 0 0 1 12 4zM4.5 20c.3-3.7 3.4-6 7.5-6s7.2 2.3 7.5 6z"/>' 1.8 "#bebebe"
w calls 24 '<path d="M7 3.5h2.6a1 1 0 0 1 .9.6l1.3 3.2a1 1 0 0 1-.3 1.1l-1.6 1.2a11 11 0 0 0 4.5 4.5l1.2-1.6a1 1 0 0 1 1.1-.3l3.2 1.3a1 1 0 0 1 .6.9V17a3.5 3.5 0 0 1-3.5 3.5A14.5 14.5 0 0 1 3.5 7 3.5 3.5 0 0 1 7 3.5z"/>' 1.8
w calls-filled 24 '<path d="M7 3.5h2.6a1 1 0 0 1 .9.6l1.3 3.2a1 1 0 0 1-.3 1.1l-1.6 1.2a11 11 0 0 0 4.5 4.5l1.2-1.6a1 1 0 0 1 1.1-.3l3.2 1.3a1 1 0 0 1 .6.9V17a3.5 3.5 0 0 1-3.5 3.5A14.5 14.5 0 0 1 3.5 7 3.5 3.5 0 0 1 7 3.5z"/>' 1.8 "#bebebe"
w phone 24 '<path d="M8.5 3.5h7A1.5 1.5 0 0 1 17 5v14a1.5 1.5 0 0 1-1.5 1.5h-7A1.5 1.5 0 0 1 7 19V5a1.5 1.5 0 0 1 1.5-1.5zM10.5 17.5h3"/>' 1.8
w settings 24 '<path d="M4 8h8.5M17.5 8H20M4 16h2.5M11.5 16H20M15 5.5a2.5 2.5 0 0 1 0 5 2.5 2.5 0 0 1 0-5zM9 13.5a2.5 2.5 0 0 1 0 5 2.5 2.5 0 0 1 0-5z"/>' 1.8
w settings-filled 24 '<path d="M4 8h8.5M17.5 8H20M4 16h2.5M11.5 16H20M15 5.5a2.5 2.5 0 0 1 0 5 2.5 2.5 0 0 1 0-5zM9 13.5a2.5 2.5 0 0 1 0 5 2.5 2.5 0 0 1 0-5z"/>' 1.8 "#bebebe"
w attach 24 '<path d="M15.5 6.5 8.4 13.6a1.75 1.75 0 0 0 2.5 2.5l7.6-7.6a3.5 3.5 0 0 0-5-5l-7.8 7.8a5.25 5.25 0 0 0 7.4 7.4l6.4-6.4"/>' 1.8
w emoji 24 '<path d="M3.5 12a8.5 8.5 0 0 0 17 0a8.5 8.5 0 0 0-17 0zM8.5 14.2a4 4 0 0 0 7 0"/><path d="M8.15 9.8a1.15 1.15 0 0 0 2.3 0a1.15 1.15 0 0 0-2.3 0zM13.55 9.8a1.15 1.15 0 0 0 2.3 0a1.15 1.15 0 0 0-2.3 0z" fill="#bebebe" stroke="none"/>' 1.8
w send 24 '<path d="M4.2 4.1a.8.8 0 0 1 1.1-.9l15 7.9a1 1 0 0 1 0 1.8l-15 7.9a.8.8 0 0 1-1.1-.9L6 13l7-1-7-1z" fill="#bebebe" stroke="none"/>' 1.8
w menu 16 '<path d="M2.5 4h11M2.5 8h11M2.5 12h11"/>'
w search 16 "<path d=\"$CIRC16_7 M10.5 10.5 14 14\"/>"
w more 16 '<path d="M7.2 3.5h1.6M7.2 8h1.6M7.2 12.5h1.6" stroke-width="2.4"/>'
w close 16 '<path d="M4 4l8 8M12 4l-8 8"/>'
w compose 16 '<path d="M10.5 2.5l3 3-8 8H2.5v-3z"/>'
w pin 16 '<path d="M9.5 2.5l4 4-2 1-2.5 2.5.5 3-1 1-6-6 1-1 3 .5L9 5zM5 11l-2.5 2.5"/>'
w check 16 '<path d="M3.5 8.5l3 3 6-6.5"/>'
w double-check 16 '<path d="M1.5 8.5l3 3 6-6.5M7.5 11.5l.5.5 6-6.5"/>'
w clock 16 '<path d="M2.5 8a5.5 5.5 0 0 0 11 0a5.5 5.5 0 0 0-11 0zM8 5v3.2l2 1.3"/>'
w error 16 "<path d=\"$C6 M8 4.8v4M8 11.2v.1\"/>"
w select 16 "<path d=\"$C6 M5.5 8.2l1.8 1.8 3.4-3.6\"/>"
w muted 16 '<path d="M4 11V7a4 4 0 0 1 7.2-2.4M12 7v4l1 1.5H5.5M6.5 14h3M2.5 2.5l11 11"/>'
w mic 16 '<path d="M6 3.5a2 2 0 0 1 4 0v4a2 2 0 0 1-4 0zM3.5 7.5a4.5 4.5 0 0 0 9 0M8 12v2.5"/>'
w reply 16 '<path d="M6 4 2.5 7.5 6 11M2.5 7.5h6a5 5 0 0 1 5 5"/>'
w forward 16 '<path d="M10 4l3.5 3.5L10 11M13.5 7.5H7a4.5 4.5 0 0 0-4.5 4.5"/>'
w copy 16 '<path d="M6.5 5h5A1.5 1.5 0 0 1 13 6.5v5a1.5 1.5 0 0 1-1.5 1.5h-5A1.5 1.5 0 0 1 5 11.5v-5A1.5 1.5 0 0 1 6.5 5zM3 10.5V3.5a1 1 0 0 1 1-1h6.5"/>'
w delete 16 '<path d="M3 4.5h10M6.5 4.5V3h3v1.5M4.5 4.5l.7 9h5.6l.7-9"/>'
w star 16 '<path d="M8 1.5l1.9 4 4.4.5-3.3 3 .9 4.4L8 11.2l-3.9 2.2.9-4.4-3.3-3 4.4-.5z" fill="#bebebe" stroke="none"/>'
w back 16 '<path d="M10 3 5 8l5 5"/>'
w forward-arrow 16 '<path d="M6 3l5 5-5 5"/>'
w down 16 '<path d="M4 6l4 4 4-4"/>'
w play 16 '<path d="M5 3.5v9l7.5-4.5z" fill="#bebebe"/>'
w pause 16 '<path d="M5 3.5h2.5v9H5zM9 3.5h2.5v9H9z" fill="#bebebe" stroke="none"/>'
w download 16 '<path d="M8 2.5v8M4.5 7 8 10.5 11.5 7M3 13.5h10"/>'
w stop 16 '<path d="M5 3.5h6A1.5 1.5 0 0 1 12.5 5v6A1.5 1.5 0 0 1 11 12.5H5A1.5 1.5 0 0 1 3.5 11V5A1.5 1.5 0 0 1 5 3.5z" fill="#bebebe"/>'
w folder 16 '<path d="M2 5a1.5 1.5 0 0 1 1.5-1.5h3l1.5 1.5h4.5A1.5 1.5 0 0 1 14 6.5v5a1.5 1.5 0 0 1-1.5 1.5h-9A1.5 1.5 0 0 1 2 11.5z"/>'
w person 16 '<path d="M5 5.5a3 3 0 0 0 6 0a3 3 0 0 0-6 0zM2.5 14a5.5 5.5 0 0 1 11 0"/>'
w person-add 16 '<path d="M3.5 5.5a2.75 2.75 0 0 0 5.5 0a2.75 2.75 0 0 0-5.5 0zM1.5 14a4.75 4.75 0 0 1 9.5 0M12.5 4.5v4M10.5 6.5h4"/>'
w users 16 '<path d="M3 5.5a2.5 2.5 0 0 0 5 0a2.5 2.5 0 0 0-5 0zM9 6a2 2 0 0 0 4 0a2 2 0 0 0-4 0zM1.5 13.5a4 4 0 0 1 8 0M9.5 13.5a3.5 3.5 0 0 1 5 0"/>'
w globe 16 "<path d=\"$C6 M2 8h12M8 2c2 2 2 10 0 12M8 2c-2 2-2 10 0 12\"/>"
w info 16 "<path d=\"$C6 M8 7.5v3.5M8 5.2v.1\"/>"
w lock 16 '<path d="M5 7h6a1.5 1.5 0 0 1 1.5 1.5v5A1.5 1.5 0 0 1 11 15H5a1.5 1.5 0 0 1-1.5-1.5v-5A1.5 1.5 0 0 1 5 7zM5.5 7V5a2.5 2.5 0 0 1 5 0v2"/>'
w bell 16 '<path d="M4 11V7a4 4 0 0 1 8 0v4l1 1.5H3zM6.5 14h3"/>'
w device 16 '<path d="M3.5 3h9A1.5 1.5 0 0 1 14 4.5v5A1.5 1.5 0 0 1 12.5 11h-9A1.5 1.5 0 0 1 2 9.5v-5A1.5 1.5 0 0 1 3.5 3zM5.5 14h5"/>'
w edit 16 '<path d="M10.5 2.5l3 3-8 8H2.5v-3z"/>'
w video 16 '<path d="M3 4h6a1.5 1.5 0 0 1 1.5 1.5v5A1.5 1.5 0 0 1 9 12H3a1.5 1.5 0 0 1-1.5-1.5v-5A1.5 1.5 0 0 1 3 4zM10.5 7l4-2v6l-4-2"/>'
w paint 16 '<path d="M3.5 3h9A1.5 1.5 0 0 1 14 4.5v6a1.5 1.5 0 0 1-1.5 1.5H7l-3 2.5V12h-.5A1.5 1.5 0 0 1 2 10.5v-6A1.5 1.5 0 0 1 3.5 3z"/>'
