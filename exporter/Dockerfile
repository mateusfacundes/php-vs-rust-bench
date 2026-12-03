FROM python:3.13-alpine
WORKDIR /app
COPY exporter.py .
EXPOSE 9100
CMD ["python", "-u", "exporter.py"]
