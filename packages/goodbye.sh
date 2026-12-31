# Before the package goes: closes the way in for devices, stops the engines and removes them. The models and the chats
# stay. Without this, services would go on that no app looks after. An update of the package doesn't come here.
if [ -d /opt/aidirectio ]; then
  /usr/libexec/aidirectio/aidirectio-helper remove-ollama || echo "AIDirectio's engines couldn't be removed." >&2
fi
