# After the package is installed: brings the services of an earlier version to this one. They have copies of their own,
# which the package doesn't touch. Without this, the window would ask for the password once more.
if [ -d /opt/aidirectio ] && [ -d /run/systemd/system ]; then
  /usr/libexec/aidirectio/aidirectio-helper update-installed || echo "Open AIDirectio to finish the update." >&2
fi
